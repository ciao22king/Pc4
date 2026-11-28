//! Thread system HLE

#[derive(Debug)]
pub struct Thread {
    pub tid: u32,
    pub name: String,
    pub state: ThreadState,
    pub entry_point: u64,
    pub stack_addr: u64,
    pub stack_size: u64,
    pub priority: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ThreadState {
    Ready,
    Running,
    Sleeping,
    Dead,
}

impl Thread {
    pub fn new(tid: u32, name: &str, entry: u64, stack_addr: u64, stack_size: u64) -> Self {
        Self {
            tid,
            name: name.to_string(),
            state: ThreadState::Ready,
            entry_point: entry,
            stack_addr,
            stack_size,
            priority: 700, // Priorità default PS4
        }
    }
}
