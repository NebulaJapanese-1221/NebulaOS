// NebulaOS - A hobby operating system
// Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use crate::kernel::framebuffer::{Color, FramebufferWriter};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub struct TaskManagerApp {
    tasks: Vec<Task>,
    next_id: u16,
}

#[derive(Clone)]
pub struct Task {
    pub id: u16,
    pub description: String,
    pub priority: u8,
    pub status: TaskStatus,
}

#[derive(Clone)]
pub enum TaskStatus {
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
