//! `"session": "continue"`: a chain link whose agent continues the previous
//! link's conversation instead of starting a new one. The agent keeps what
//! it already read, and (with the same agent, model, tools and system text)
//! its prompt cache, so a short follow-up link costs a follow-up turn
//! instead of a whole new agent. Only when the two links match: otherwise
//! the link starts a new conversation, and auto says why.

use crate::brands::{self, session};
use crate::catalog::Tool;
use crate::compose::{Continued, Plan};
use crate::config::Workspace;
use crate::exec::report::Report;

/// A finished link's conversation, as the next link would continue it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Thread {
    /// The agent it ran on, and the conversation's id.
    pub brand: String,
    pub id: String,
    /// What the conversation had cost in all, as its agent reported it
    /// (the next link is charged only for what it adds).
    pub cost: Option<f64>,
    pub shape: Shape,
    /// What auto told the agent in it (see [`said_in`]).
    pub said: String,
}

/// What must match for a conversation to be continued usefully: the agent,
/// the model, the tools loaded and the system text (the start of the
/// prompt cache).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shape {
    pub brand: String,
    pub model: Option<String>,
    pub tools: Option<Vec<Tool>>,
    pub system: Option<String>,
}

impl Shape {
    /// A link's conversation as planned: its last step's (with several
    /// steps, the last one runs in a conversation of its own).
    pub fn last(plan: &Plan) -> Option<Shape> {
        let req = &plan.steps.last()?.request;
        Some(Shape {
            brand: plan.brand.clone(),
            model: req.model.clone(),
            tools: req.shared_tools.clone().or_else(|| req.tools.clone()),
            system: req.system.clone(),
        })
    }

    /// The conversation a link starts in: its first step's.
    pub fn first(plan: &Plan) -> Option<Shape> {
        let req = &plan.steps.first()?.request;
        Some(Shape {
            brand: plan.brand.clone(),
            model: req.model.clone(),
            tools: req.shared_tools.clone().or_else(|| req.tools.clone()),
            system: req.system.clone(),
        })
    }
}

/// What auto told the agent in the conversation a link planned as `plan`
/// leaves: its last step's prompt (and the live-notes explanation a real
/// run adds to it), after `earlier` when the link itself continued the
/// conversation before it (with one step: with several, the last runs in
/// a conversation of its own).
pub(crate) fn said_in(plan: &Plan, brand: &str, earlier: Option<&str>) -> String {
    let mut said = match earlier {
        Some(text) if plan.steps.len() == 1 => format!("{text}\n\n"),
        _ => String::new(),
    };
    if let Some(step) = plan.steps.last() {
        said.push_str(&step.request.prompt);
    }
    if let Some(text) = crate::exec::notes_explained(plan, brand) {
        said.push_str(text);
    }
    said
}

/// The conversation a link that finished well leaves for the next link:
/// its one unit's successful attempt, whose last step finished its turn
/// (a CLI that crashed or timed out may have saved nothing to continue).
/// `earlier`: what the conversation held before, when the link continued it.
pub(crate) fn of(plan: &Plan, report: &Report, earlier: Option<&str>) -> Option<Thread> {
    let [unit] = report.units.as_slice() else {
        return None;
    };
    let attempt = unit.attempts.last().filter(|a| a.ok)?;
    let step = attempt.steps.last()?;
    if step.exit_code != Some(0) || step.timed_out {
        return None;
    }
    let mut shape = Shape::last(plan)?;
    // A fallback agent finished it: the conversation is that agent's.
    shape.brand = attempt.brand.clone();
    Some(Thread {
        brand: attempt.brand.clone(),
        id: step.session.clone()?,
        cost: step.session_cost_usd.or(step.usage.cost_usd),
        said: said_in(plan, &attempt.brand, earlier),
        shape,
    })
}

/// Planning ahead (a dry run, the checks before a chain starts): whether a
/// link would continue the previous link's conversation, planned as
/// `prev` (`earlier`: what that conversation held before, when `prev`
/// continued one). `Ok`: what it would continue; `Err`: why it can't.
pub(crate) fn planned(
    ws: &Workspace,
    prev: Option<&Plan>,
    earlier: Option<&str>,
    next: &Plan,
) -> Result<Continued, String> {
    let (prev_plan, prev) = prev
        .and_then(|p| Some((p, Shape::last(p)?)))
        .ok_or_else(|| "there is no earlier link in this run".to_string())?;
    let next = Shape::first(next).ok_or_else(|| "it has no step".to_string())?;
    match gap(ws, &prev, &next) {
        Some(why) => Err(why),
        None => Ok(Continued {
            said: said_in(prev_plan, &prev.brand, earlier),
            system: prev.system,
        }),
    }
}

/// Why a link can't continue a conversation of shape `prev`: `None` when
/// it can. `next` is the link's own first step as planned on its own.
pub(crate) fn gap(ws: &Workspace, prev: &Shape, next: &Shape) -> Option<String> {
    if prev.brand != next.brand {
        return Some(format!(
            "it runs on {}, and the conversation is {}'s",
            next.brand, prev.brand
        ));
    }
    let Some(brand) = brands::find(&ws.config, &next.brand) else {
        return Some(format!("{} is not a known agent", next.brand));
    };
    if brand.is_custom() || !session::caps(brand.id()).resume {
        return Some(format!(
            "auto can't continue a {} conversation",
            brand.display_name()
        ));
    }
    if prev.model != next.model {
        let name = |m: &Option<String>| m.clone().unwrap_or_else(|| "the default".into());
        return Some(format!(
            "it uses model {}, and the conversation {} (a prompt cache is per model)",
            name(&next.model),
            name(&prev.model)
        ));
    }
    if brand.narrows_tools() && prev.tools != next.tools {
        return Some(
            "it loads other tools than the previous link (its prompt cache would start over); \
             links that differ only by \"edit\" share their tools"
                .into(),
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> Workspace {
        Workspace {
            home: std::env::temp_dir(),
            config: crate::config::Config::default(),
        }
    }

    fn shape(brand: &str, model: Option<&str>, tools: Option<Vec<Tool>>) -> Shape {
        Shape {
            brand: brand.into(),
            model: model.map(String::from),
            tools,
            system: None,
        }
    }

    #[test]
    fn continues_only_the_same_agent_model_and_tools() {
        let ws = ws();
        let base = shape("claude", Some("opus"), Some(vec![Tool::Read, Tool::Edit]));
        assert_eq!(gap(&ws, &base, &base.clone()), None);
        // The system text may differ: the link keeps the conversation's.
        let other_skills = Shape {
            system: Some("skills".into()),
            ..base.clone()
        };
        assert_eq!(gap(&ws, &base, &other_skills), None);
        let why = |next: Shape| gap(&ws, &base, &next).unwrap_or_default();
        assert!(why(shape("codex", Some("opus"), base.tools.clone())).contains("runs on codex"));
        assert!(why(shape("claude", Some("haiku"), base.tools.clone())).contains("model haiku"));
        assert!(why(shape(
            "claude",
            Some("opus"),
            Some(vec![Tool::Read, Tool::Web])
        ))
        .contains("other tools"));
    }

    #[test]
    fn an_unknown_agent_starts_over() {
        let ws = ws();
        let s = shape("nobody", None, None);
        assert!(gap(&ws, &s, &s.clone()).is_some());
    }
}
