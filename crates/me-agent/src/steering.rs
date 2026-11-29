//! Mid-task steering FIFO queue matching VS Code Copilot Agent's
//! "Steer the agent mid-task by sending follow-up messages. They queue and apply in order."

use crate::session::ContextAttachment;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum AgentRunState {
    #[default]
    Idle,
    Running,
    Paused,
    Completed,
    Cancelled,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingSteer {
    pub id: u64,
    pub message: String,
    pub attachments: Vec<ContextAttachment>,
}

/// Ordered FIFO steering queue consumed automatically between active Agent tool turns.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SteerQueue {
    items: VecDeque<PendingSteer>,
    next_id: u64,
}

impl SteerQueue {
    pub fn enqueue(
        &mut self,
        message: impl Into<String>,
        attachments: Vec<ContextAttachment>,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.items.push_back(PendingSteer {
            id,
            message: message.into(),
            attachments,
        });
        id
    }

    pub fn dequeue_next(&mut self) -> Option<PendingSteer> {
        self.items.pop_front()
    }

    pub fn remove_by_id(&mut self, id: u64) -> bool {
        if let Some(pos) = self.items.iter().position(|p| p.id == id) {
            self.items.remove(pos);
            true
        } else {
            false
        }
    }

    pub fn items(&self) -> &VecDeque<PendingSteer> {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }
}
