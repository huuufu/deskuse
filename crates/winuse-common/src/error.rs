use thiserror::Error;

/// Unified error type across all DeskUse crates.
#[derive(Debug, Error)]
pub enum WinUseError {
    #[error(
        "EMERGENCY_STOPPED: Global kill switch is active. Reset emergency stop before resuming."
    )]
    EmergencyStopped,

    #[error("HUMAN_TAKEOVER: User manually took over desktop control.")]
    HumanTakeoverActive,

    #[error("USER_CONTROL: Physical mouse or keyboard input detected ({reason}); control yielded back to the user.")]
    UserControlYielded { reason: String },

    #[error("CONTROL_RETURNED: The person used the PC ({reason}), so this action was not carried out, or not to its end. They have stopped since, and control is back. The screen may have changed: call observe, then go on with the task.")]
    ControlReturned { reason: String },

    #[error("LOOK_ONLY: The person lets the AI look, but not change anything: no mouse, no keyboard, no windows, no programs, no commands, no files, nothing in the browser. Nothing was done. Tell them what you would do, point it out to them, or ask them to turn off \"Look, but do not touch\" in the settings of DeskUse (control_guard.look_only).")]
    LookOnly,

    #[error("CANCELLED: The client took this call back; it was ended where it was.")]
    Cancelled,

    #[error("POLICY_DENIED: {0}")]
    PolicyDenied(String),

    #[error("APPROVAL_DENIED: {0}")]
    ApprovalDenied(String),

    #[error("APPROVAL_TIMEOUT: User approval timed out after {timeout_sec}s (fail-closed).")]
    ApprovalTimeout { timeout_sec: u64 },

    #[error("ELEMENT_NOT_FOUND: {0}")]
    ElementNotFound(String),

    #[error("STALE_ELEMENT: {0}")]
    StaleElement(String),

    #[error("STALE_OBSERVATION_ID: {0}")]
    StaleObservation(String),

    #[error("WINDOW_NOT_FOUND: Window handle hwnd={0} is invalid or no longer exists.")]
    WindowNotFound(isize),

    #[error("FOCUS_FAILED: {0}")]
    FocusFailed(String),

    #[error("INPUT_BLOCKED: {0}")]
    InputBlocked(String),

    /// More than one window or control fits.
    #[error("AMBIGUOUS: {0}")]
    Ambiguous(String),

    #[error("INVALID_PARAMS: {0}")]
    InvalidParams(String),

    #[error("TIMEOUT: {0}")]
    Timeout(String),

    #[error("NOT_SUPPORTED: {0}")]
    NotSupported(String),

    #[error("IO_ERROR: {0}")]
    Io(#[from] std::io::Error),

    #[error("INTERNAL: {0}")]
    Internal(String),

    /// An error together with text from the screen that helps to go on. That text is nothing
    /// the server says, so it is kept apart from the message.
    #[error("{error}")]
    WithScreenText {
        error: Box<WinUseError>,
        screen: String,
    },
}

impl WinUseError {
    /// There is no control with this number.
    pub fn no_element(id: u32) -> Self {
        Self::ElementNotFound(format!(
            "SoM element_id={id} not found in latest observation."
        ))
    }

    /// Machine-readable short error code for MCP tool responses.
    pub fn code(&self) -> &'static str {
        match self {
            Self::EmergencyStopped => "EMERGENCY_STOPPED",
            Self::HumanTakeoverActive => "HUMAN_TAKEOVER",
            Self::UserControlYielded { .. } => "USER_CONTROL",
            Self::ControlReturned { .. } => "CONTROL_RETURNED",
            Self::LookOnly => "LOOK_ONLY",
            Self::Cancelled => "CANCELLED",
            Self::PolicyDenied(_) => "POLICY_DENIED",
            Self::ApprovalDenied(_) => "APPROVAL_DENIED",
            Self::ApprovalTimeout { .. } => "APPROVAL_TIMEOUT",
            Self::ElementNotFound(_) => "ELEMENT_NOT_FOUND",
            Self::StaleElement(_) => "STALE_ELEMENT",
            Self::StaleObservation(_) => "STALE_OBSERVATION_ID",
            Self::WindowNotFound(_) => "WINDOW_NOT_FOUND",
            Self::FocusFailed(_) => "FOCUS_FAILED",
            Self::InputBlocked(_) => "INPUT_BLOCKED",
            Self::Ambiguous(_) => "AMBIGUOUS",
            Self::InvalidParams(_) => "INVALID_PARAMS",
            Self::Timeout(_) => "TIMEOUT",
            Self::NotSupported(_) => "NOT_SUPPORTED",
            Self::Io(_) => "IO_ERROR",
            Self::Internal(_) => "INTERNAL",
            Self::WithScreenText { error, .. } => error.code(),
        }
    }

    pub fn with_screen_text(self, screen: String) -> Self {
        Self::WithScreenText {
            error: Box::new(self),
            screen,
        }
    }

    /// Text from the screen that goes with this error.
    pub fn screen_text(&self) -> Option<&str> {
        match self {
            Self::WithScreenText { screen, .. } => Some(screen),
            _ => None,
        }
    }
}

pub type WinUseResult<T> = Result<T, WinUseError>;
