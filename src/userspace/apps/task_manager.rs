use crate::kernel::framebuffer::{Color, FramebufferWriter};

pub struct TaskManagerApp {
    tasks: Vec<Task>,
    next_id: u16,
}

#[derive(Clone)]
struct Task {
    id: u16,
    description: String,
    priority: u8,
    status: TaskStatus,
}

enum TaskStatus {
    Pending,
    Active,
    Completed,
}

impl Default for TaskStatus {
    fn default() -> Self {
        TaskStatus::Pending
    }
}

impl TaskManagerApp {
    pub fn new() -> Self {
        Self {
            tasks: Vec::new(),
            next_id: 1,
        }
    }

    pub fn add_task(&mut self, description: &str, priority: u8) {
        let task = Task {
            id: self.next_id,
            description: description.to_string(),
            priority,
            status: TaskStatus::Pending,
        };
        self.tasks.push(task);
        self.next_id += 1;
    }

    pub fn get_tasks(&self) -> &[Task] {
        &self.tasks
    }

    pub fn task_count(&self) -> usize {
        self.tasks.len()
    }
}

impl Default for TaskManagerApp {
    fn default() -> Self {
        Self::new()
    }
}
