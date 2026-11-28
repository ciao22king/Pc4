//! Process system HLE

#[derive(Debug)]
pub struct Process {
    pub pid: u32,
    pub name: String,
    pub state: ProcessState,
    pub exit_code: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ProcessState {
    Running,
    Stopped,
    Zombie,
}

impl Process {
    pub fn new(pid: u32, name: &str) -> Self {
        Self {
            pid,
            name: name.to_string(),
            state: ProcessState::Running,
            exit_code: None,
        }
    }
}
