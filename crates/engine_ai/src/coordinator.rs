//! Multi-Agent Realtime Session Coordinator (`AgentInfo`, `AgentActivity`, `MultiAgentCoordinator`).

use chrono::{DateTime, Utc};
use engine_core::hooks::core_hooks;
use engine_core::EngineContext;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentInfo {
    pub agent_id: String,
    pub role: String,
    pub connected_at: DateTime<Utc>,
    pub actions_performed: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentActivity {
    pub timestamp: DateTime<Utc>,
    pub agent_id: String,
    pub tool: String,
    pub summary: String,
}

/// Shared coordinator managing multiple concurrent AI agents, entity locks, and live activity feed.
pub struct MultiAgentCoordinator {
    pub agents: RwLock<HashMap<String, AgentInfo>>,
    pub entity_locks: RwLock<HashMap<String, String>>,
    pub activity_feed: RwLock<VecDeque<AgentActivity>>,
    /// Render-mode/preset/camera/PIE requests polled by the live Vulkan Editor on the main thread.
    pub pending_editor_actions: RwLock<VecDeque<Value>>,
}

impl Default for MultiAgentCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiAgentCoordinator {
    pub fn new() -> Self {
        Self {
            agents: RwLock::new(HashMap::new()),
            entity_locks: RwLock::new(HashMap::new()),
            activity_feed: RwLock::new(VecDeque::with_capacity(256)),
            pending_editor_actions: RwLock::new(VecDeque::new()),
        }
    }

    pub fn register_agent(&self, agent_id: impl Into<String>, role: impl Into<String>) {
        let id = agent_id.into();
        self.agents.write().insert(
            id.clone(),
            AgentInfo {
                agent_id: id,
                role: role.into(),
                connected_at: Utc::now(),
                actions_performed: 0,
            },
        );
    }

    pub fn record_activity(
        &self,
        agent_id: &str,
        tool: &str,
        summary: impl Into<String>,
        ctx: &EngineContext,
    ) {
        let summary = summary.into();
        if let Some(a) = self.agents.write().get_mut(agent_id) {
            a.actions_performed += 1;
        }
        let item = AgentActivity {
            timestamp: Utc::now(),
            agent_id: agent_id.to_string(),
            tool: tool.to_string(),
            summary: summary.clone(),
        };
        let mut feed = self.activity_feed.write();
        if feed.len() >= 256 {
            feed.pop_front();
        }
        feed.push_back(item);

        ctx.hooks.do_action(
            core_hooks::AI_AGENT_ACTION,
            agent_id,
            &json!({ "tool": tool, "summary": summary }),
        );
    }

    pub fn drain_editor_actions(&self) -> Vec<Value> {
        self.pending_editor_actions.write().drain(..).collect()
    }

    pub fn recent_activity(&self, limit: usize) -> Vec<AgentActivity> {
        self.activity_feed
            .read()
            .iter()
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn can_agent_mutate(
        &self,
        agent_id: &str,
        target_entity: Option<&str>,
    ) -> Result<(), String> {
        if let Some(agent) = self.agents.read().get(agent_id) {
            if matches!(
                agent.role.to_ascii_lowercase().as_str(),
                "reviewer" | "observer"
            ) {
                return Err(format!(
                    "Agent '{}' with role '{}' is read-only",
                    agent_id, agent.role
                ));
            }
        }
        if let Some(entity) = target_entity {
            if let Some(owner) = self.entity_locks.read().get(entity) {
                if owner != agent_id {
                    return Err(format!(
                        "Entity '{}' is locked by agent '{}'",
                        entity, owner
                    ));
                }
            }
        }
        Ok(())
    }
}
