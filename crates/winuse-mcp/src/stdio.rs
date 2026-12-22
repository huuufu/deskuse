use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use tokio::io::{self, AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc;

use crate::protocol::{JsonRpcRequest, JsonRpcResponse, McpDispatcher};

/// The one client of this transport.
const CLIENT: &str = "";

/// Line-delimited JSON-RPC 2.0 over stdin/stdout for Claude Code, Codex, Cursor and others.
/// `client_is_gone` is asked once the client has closed its end: what is still running is
/// ended when the client itself has ended, and carried out when it only had nothing more to
/// ask.
pub async fn run_stdio_server(
    dispatcher: Arc<McpDispatcher>,
    client_is_gone: impl Fn() -> bool,
) -> Result<()> {
    serve(
        dispatcher,
        BufReader::new(io::stdin()),
        io::stdout(),
        client_is_gone,
    )
    .await
}

/// Tool calls are carried out one after the other, in the order in which they came. Reading
/// goes on meanwhile, so that a call can be taken back while it runs, and a client that asks
/// whether the server is still there gets its answer at once.
async fn serve(
    dispatcher: Arc<McpDispatcher>,
    mut input: impl AsyncBufRead + Unpin,
    mut output: impl AsyncWrite + Unpin + Send + 'static,
    client_is_gone: impl Fn() -> bool,
) -> Result<()> {
    let (answers, mut outbox) = mpsc::unbounded_channel::<JsonRpcResponse>();
    let writer = tokio::spawn(async move {
        while let Some(answer) = outbox.recv().await {
            let mut line = serde_json::to_string(&answer)?;
            line.push('\n');
            output.write_all(line.as_bytes()).await?;
            output.flush().await?;
        }
        Ok::<_, anyhow::Error>(())
    });
    let (queue, mut calls) = mpsc::unbounded_channel();
    let mut worker = tokio::spawn({
        let answers = answers.clone();
        async move {
            while let Some(call) = calls.recv().await {
                if let Some(answer) = std::pin::Pin::from(call).await {
                    let _ = answers.send(answer);
                }
            }
        }
    });

    let mut line = Vec::new();
    loop {
        line.clear();
        if input.read_until(b'\n', &mut line).await? == 0 {
            break;
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        match serde_json::from_slice::<JsonRpcRequest>(&line) {
            Ok(request) => {
                let is_call = request.is_tool_call();
                let answer = dispatcher.accept(CLIENT, request);
                if is_call {
                    let _ = queue.send(Box::new(answer));
                } else if let Some(answer) = answer.await {
                    let _ = answers.send(answer);
                }
            }
            Err(e) => {
                let why = format!("Parse error: {e}");
                let _ = answers.send(JsonRpcResponse::err(None, -32700, why));
            }
        }
        if writer.is_finished() {
            // Nobody reads the answers any more.
            break;
        }
    }

    drop(queue);
    loop {
        tokio::select! {
            _ = &mut worker => break,
            () = tokio::time::sleep(Duration::from_millis(150)) => {
                if writer.is_finished() || client_is_gone() {
                    dispatcher.call_off_all(CLIENT);
                }
            }
        }
    }
    drop(answers);
    writer.await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Instant;

    use serde_json::{json, Value};
    use tokio::io::DuplexStream;
    use winuse_common::{AppConfig, IsolationMode, RuntimeState};
    use winuse_isolation::IsolationManager;
    use winuse_security::{ApprovalBroker, PolicyEngine};
    use winuse_sys::ShellManager;

    use crate::tools::ToolRegistry;

    struct Client {
        to: Option<DuplexStream>,
        from: BufReader<DuplexStream>,
        gone: Arc<AtomicBool>,
        server: tokio::task::JoinHandle<Result<()>>,
        runtime: Arc<RuntimeState>,
    }

    impl Client {
        fn new() -> Self {
            let cfg = AppConfig::default();
            let runtime = RuntimeState::new(IsolationMode::Host);
            runtime.set_look_only(true);
            let policy = Arc::new(PolicyEngine::from_default());
            let isolation =
                IsolationManager::new(cfg.clone(), Arc::clone(&runtime), Arc::clone(&policy));
            let tools = ToolRegistry::new(
                cfg,
                Arc::clone(&runtime),
                policy,
                ApprovalBroker::new(Arc::clone(&runtime)),
                isolation,
                ShellManager::new(),
            );
            let (to, input) = tokio::io::duplex(1 << 16);
            let (output, from) = tokio::io::duplex(1 << 16);
            let gone = Arc::new(AtomicBool::new(false));
            let server = tokio::spawn({
                let gone = Arc::clone(&gone);
                let dispatcher = McpDispatcher::new(tools);
                async move {
                    let is_gone = move || gone.load(Ordering::Acquire);
                    serve(dispatcher, BufReader::new(input), output, is_gone).await
                }
            });
            Self {
                to: Some(to),
                from: BufReader::new(from),
                gone,
                server,
                runtime,
            }
        }

        async fn send(&mut self, message: Value) {
            let line = format!("{message}\n");
            let to = self.to.as_mut().unwrap();
            to.write_all(line.as_bytes()).await.unwrap();
        }

        /// Wait for `ms` inside of the server.
        async fn call_wait(&mut self, id: u64, ms: u64) {
            self.send(json!({
                "jsonrpc": "2.0", "id": id, "method": "tools/call",
                "params": {"name": "deskuse", "arguments": {"action": "wait", "ms": ms}}
            }))
            .await;
        }

        async fn take_back(&mut self, id: u64) {
            self.send(json!({
                "jsonrpc": "2.0", "method": "notifications/cancelled",
                "params": {"requestId": id, "reason": "the person pressed Esc"}
            }))
            .await;
        }

        async fn answer(&mut self) -> Value {
            let mut line = String::new();
            let read = self.from.read_line(&mut line);
            let read = tokio::time::timeout(Duration::from_secs(20), read);
            read.await.expect("an answer").unwrap();
            serde_json::from_str(&line).unwrap()
        }
    }

    #[tokio::test]
    async fn the_server_answers_while_a_call_runs_and_keeps_calls_in_order() {
        let mut client = Client::new();
        client.call_wait(1, 400).await;
        client.call_wait(2, 50).await;
        let ping = json!({"jsonrpc": "2.0", "id": 3, "method": "ping"});
        client.send(ping).await;
        let order = [
            client.answer().await["id"].clone(),
            client.answer().await["id"].clone(),
            client.answer().await["id"].clone(),
        ];
        assert_eq!(order, [json!(3), json!(1), json!(2)]);
        // A line that is not even text does not end the server.
        let to = client.to.as_mut().unwrap();
        to.write_all(b"\xff\xfe{\n\n").await.unwrap();
        assert_eq!(client.answer().await["error"]["code"], -32700);
        // The client closes its end after the last request: it still gets the answer.
        client.call_wait(4, 300).await;
        client.to = None;
        assert_eq!(client.answer().await["id"], 4);
        client.server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn a_call_that_is_taken_back_ends_at_once_and_is_not_answered() {
        let mut client = Client::new();
        let started = Instant::now();
        client.call_wait(1, 15_000).await;
        client.call_wait(2, 15_000).await;
        client.call_wait(3, 60).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        // The one that waits in line and the one that runs.
        client.take_back(2).await;
        client.take_back(1).await;
        // Nobody knows this one.
        client.take_back(99).await;
        assert_eq!(client.answer().await["id"], 3);
        assert!(started.elapsed() < Duration::from_secs(8));
        let log = client.runtime.snapshot(10).recent_actions;
        let seen: Vec<&str> = log.iter().map(|a| a.summary.as_str()).collect();
        assert!(seen.contains(&"taken back by the client"), "{seen:?}");
        client.to = None;
        client.server.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn nothing_goes_on_for_a_client_that_has_ended() {
        let mut client = Client::new();
        let started = Instant::now();
        client.call_wait(1, 15_000).await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        client.gone.store(true, Ordering::Release);
        client.to = None;
        client.server.await.unwrap().unwrap();
        assert!(started.elapsed() < Duration::from_secs(8));
    }
}
