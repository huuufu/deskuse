package main

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"net/http"
	"net/http/httputil"
	"net/url"
	"os"
	"os/signal"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"syscall"
	"time"

	"tailscale.com/tsnet"
)

type Event struct {
	Event      string `json:"event"`
	Hostname   string `json:"hostname,omitempty"`
	StateDir   string `json:"state_dir,omitempty"`
	AuthURL    string `json:"auth_url,omitempty"`
	EnableURL  string `json:"enable_url,omitempty"`
	PublicURL  string `json:"public_url,omitempty"`
	McpURL     string `json:"mcp_url,omitempty"`
	DNSName    string `json:"dns_name,omitempty"`
	Message    string `json:"message,omitempty"`
	BackendSt  string `json:"backend_state,omitempty"`
}

var (
	emitMu       sync.Mutex
	lastEventKey string
	urlRe        = regexp.MustCompile(`https://[a-zA-Z0-9\.\-/_?=&%:]+`)
)

func emit(ev Event) {
	emitMu.Lock()
	defer emitMu.Unlock()
	b, err := json.Marshal(ev)
	if err != nil {
		return
	}
	key := string(b)
	if key == lastEventKey && ev.Event != "ready" {
		return
	}
	lastEventKey = key
	fmt.Println(key)
}

func extractURL(s string) string {
	m := urlRe.FindString(s)
	return strings.TrimRight(m, ".,;)'\"")
}

func main() {
	var (
		targetAddr = flag.String("target", "http://127.0.0.1:8765", "Local HTTP backend to reverse proxy")
		hostname   = flag.String("hostname", "deskuse", "Persistent Tailscale node hostname")
		stateDir   = flag.String("state-dir", "", "Persistent tsnet state directory")
		authKey    = flag.String("auth-key", "", "Optional TS_AUTHKEY for unattended login")
		verbose    = flag.Bool("verbose", false, "Emit verbose tsnet logs to stderr")
	)
	flag.Parse()

	targetURL, err := url.Parse(*targetAddr)
	if err != nil {
		emit(Event{Event: "error", Message: fmt.Sprintf("invalid --target: %v", err)})
		os.Exit(1)
	}

	dir := strings.TrimSpace(*stateDir)
	if dir == "" {
		cfgBase, _ := os.UserConfigDir()
		if cfgBase == "" {
			cfgBase = "."
		}
		dir = filepath.Join(cfgBase, "DeskUse", "tsnet_state")
	}
	if err := os.MkdirAll(dir, 0o700); err != nil {
		emit(Event{Event: "error", Message: fmt.Sprintf("failed creating state-dir: %v", err)})
		os.Exit(1)
	}

	cleanHost := strings.TrimSpace(*hostname)
	if cleanHost == "" {
		cleanHost = "deskuse"
	}

	emit(Event{
		Event:    "starting",
		Hostname: cleanHost,
		StateDir: dir,
		Message:  "Initializing embedded userspace Tailscale node (no driver/VPN install required)",
	})

	ctx, cancel := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer cancel()

	// Exit cleanly if parent process closes stdin pipe (prevents orphan sidecars).
	go func() {
		_, _ = io.Copy(io.Discard, os.Stdin)
		cancel()
	}()

	srv := &tsnet.Server{
		Dir:      dir,
		Hostname: cleanHost,
		AuthKey:  strings.TrimSpace(*authKey),
	}
	if !*verbose {
		srv.Logf = func(string, ...any) {}
	} else {
		srv.Logf = func(format string, args ...any) {
			fmt.Fprintf(os.Stderr, "[tsnet] "+format+"\n", args...)
		}
	}
	srv.UserLogf = func(format string, args ...any) {
		msg := fmt.Sprintf(format, args...)
		if u := extractURL(msg); strings.Contains(u, "tailscale.com") {
			if strings.Contains(u, "/f/funnel") {
				emit(Event{
					Event:     "needs_funnel_enable",
					Hostname:  cleanHost,
					EnableURL: u,
					Message:   "Open the Tailscale link to enable Funnel once for your *.ts.net address",
				})
			} else {
				emit(Event{
					Event:    "needs_login",
					Hostname: cleanHost,
					AuthURL:  u,
					Message:  "Sign in to Tailscale once to get a stable *.ts.net address",
				})
			}
		} else if *verbose {
			fmt.Fprintf(os.Stderr, "[tsnet-user] %s\n", msg)
		}
	}
	defer srv.Close()

	if err := srv.Start(); err != nil {
		emit(Event{Event: "error", Message: fmt.Sprintf("tsnet start failed: %v", err)})
		os.Exit(1)
	}

	lc, err := srv.LocalClient()
	if err != nil {
		emit(Event{Event: "error", Message: fmt.Sprintf("tsnet LocalClient failed: %v", err)})
		os.Exit(1)
	}

	// Poll status until logged in & Running.
	var dnsName string
	var selfNodeID string
	for {
		if ctx.Err() != nil {
			return
		}
		st, err := lc.Status(ctx)
		if err == nil && st != nil {
			if st.Self != nil {
				if st.Self.DNSName != "" {
					dnsName = strings.TrimSuffix(st.Self.DNSName, ".")
				}
				if st.Self.ID != "" {
					selfNodeID = string(st.Self.ID)
				}
			}
			if st.AuthURL != "" {
				emit(Event{
					Event:     "needs_login",
					Hostname:  cleanHost,
					AuthURL:   st.AuthURL,
					BackendSt: st.BackendState,
					Message:   "Sign in to Tailscale once to get a stable *.ts.net address",
				})
			}
			if st.BackendState == "Running" && dnsName != "" {
				break
			}
		}
		select {
		case <-ctx.Done():
			return
		case <-time.After(1500 * time.Millisecond):
		}
	}

	// Wait for HTTPS cert domain + ListenFunnel readiness (auto-retrying while user clicks Enable Funnel).
	var lnNet http.Handler

	proxy := httputil.NewSingleHostReverseProxy(targetURL)
	proxy.FlushInterval = -1 // Critical for Streamable HTTP / SSE zero-buffer streaming.
	origDirector := proxy.Director
	proxy.Director = func(req *http.Request) {
		origDirector(req)
		req.Host = dnsName
		req.Header.Set("X-Forwarded-Host", dnsName)
		req.Header.Set("X-Forwarded-Proto", "https")
	}
	proxy.ErrorHandler = func(w http.ResponseWriter, r *http.Request, proxyErr error) {
		if errors.Is(proxyErr, context.Canceled) {
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusBadGateway)
		_, _ = w.Write([]byte(`{"error":"local_backend_unreachable"}`))
	}
	lnNet = proxy
	certBackoff := 2 * time.Second

	for {
		if ctx.Err() != nil {
			return
		}

		// Query official Tailscale interactive Funnel enablement API first if needed.
		queryEnableInfo := func() (string, string) {
			if info, qErr := lc.QueryFeature(ctx, "funnel"); qErr == nil && info != nil {
				if info.URL != "" {
					txt := strings.TrimSpace(info.Text)
					if txt == "" {
						txt = fmt.Sprintf("Click the official Tailscale link to enable Funnel once for %s", dnsName)
					}
					return info.URL, txt
				}
			}
			if selfNodeID != "" {
				return fmt.Sprintf("https://login.tailscale.com/f/funnel?node=%s", url.QueryEscape(selfNodeID)),
					fmt.Sprintf("Click the official Tailscale link to enable Funnel once for %s", dnsName)
			}
			return "https://login.tailscale.com/admin/acls",
				fmt.Sprintf("Enable Funnel in your Tailscale ACL policy for %s", dnsName)
		}

		certs := srv.CertDomains()
		if len(certs) == 0 {
			enableURL, msg := queryEnableInfo()
			emit(Event{
				Event:     "needs_funnel_enable",
				Hostname:  cleanHost,
				DNSName:   dnsName,
				EnableURL: enableURL,
				Message:   msg,
			})
			select {
			case <-ctx.Done():
				return
			case <-time.After(3 * time.Second):
				continue
			}
		}
		if certs[0] != "" {
			dnsName = strings.TrimSuffix(certs[0], ".")
		}

		ln, err := srv.ListenFunnel("tcp", ":443")
		if err != nil {
			enableURL, msg := queryEnableInfo()
			emit(Event{
				Event:     "needs_funnel_enable",
				Hostname:  cleanHost,
				DNSName:   dnsName,
				EnableURL: enableURL,
				Message:   msg,
			})
			select {
			case <-ctx.Done():
				return
			case <-time.After(3 * time.Second):
				continue
			}
		}

		// Pre-warm Let's Encrypt TLS certificate BEFORE announcing ready so the user's
		// very first Gemini custom connector probe succeeds instantly instead of timing out.
		// Delay emitting `issuing_cert` briefly so cached certs transition straight to `ready`
		// without preempting startup banners with a transient status.
		// Synchronize timer callback and completion with a mutex so a late `issuing_cert`
		// can NEVER be emitted after `ready` and clobber the active public URL.
		var certMu sync.Mutex
		certDone := false
		issuingTimer := time.AfterFunc(1500*time.Millisecond, func() {
			certMu.Lock()
			defer certMu.Unlock()
			if !certDone && ctx.Err() == nil {
				emit(Event{
					Event:    "issuing_cert",
					Hostname: cleanHost,
					DNSName:  dnsName,
					Message:  "Requesting the HTTPS certificate (this can take a little while the first time)",
				})
			}
		})
		certCtx, certCancel := context.WithTimeout(ctx, 60*time.Second)
		_, _, certErr := lc.CertPair(certCtx, dnsName)
		certCancel()
		certMu.Lock()
		certDone = true
		issuingTimer.Stop()
		certMu.Unlock()

		if ctx.Err() != nil {
			_ = ln.Close()
			return
		}
		if certErr != nil {
			_ = ln.Close()
			emit(Event{
				Event:    "cert_error",
				Hostname: cleanHost,
				DNSName:  dnsName,
				Message:  fmt.Sprintf("HTTPS certificate provisioning failed for %s: %v (retrying in %s)", dnsName, certErr, certBackoff),
			})
			if *verbose {
				fmt.Fprintf(os.Stderr, "[tsfunnel] cert prewarm failed (%s): %v\n", dnsName, certErr)
			}
			select {
			case <-ctx.Done():
				return
			case <-time.After(certBackoff):
				certBackoff *= 2
				if certBackoff > 30*time.Second {
					certBackoff = 30 * time.Second
				}
				continue
			}
		}
		certBackoff = 2 * time.Second

		publicURL := "https://" + dnsName
		emit(Event{
			Event:     "ready",
			Hostname:  cleanHost,
			DNSName:   dnsName,
			PublicURL: publicURL,
			McpURL:    publicURL + "/mcp",
			Message:   "Embedded Tailscale Funnel active (stable *.ts.net HTTPS address)",
		})

		httpSrv := &http.Server{
			Handler:           lnNet,
			ReadHeaderTimeout: 30 * time.Second,
		}
		serveCtx, serveCancel := context.WithCancel(ctx)
		go func(s *http.Server, l io.Closer) {
			<-serveCtx.Done()
			if ctx.Err() != nil {
				shutCtx, shutCancel := context.WithTimeout(context.Background(), 3*time.Second)
				defer shutCancel()
				_ = s.Shutdown(shutCtx)
				_ = l.Close()
			}
		}(httpSrv, ln)

		serveErr := httpSrv.Serve(ln)
		serveCancel()
		_ = ln.Close()

		if serveErr != nil && !errors.Is(serveErr, http.ErrServerClosed) && ctx.Err() == nil {
			emit(Event{Event: "error", Message: fmt.Sprintf("funnel http serve error: %v", serveErr)})
			select {
			case <-ctx.Done():
				return
			case <-time.After(2 * time.Second):
				continue
			}
		}
		return
	}
}
