//! A chain's cost caps: the chain's own cap (what the whole run may
//! spend) and each link's (its flow's `max_cost`).
//!
//! - **The chain's cap:** `--max-cost`, else the saved chain's `max_cost`,
//!   else, when every link's flow has a `max_cost`, their sum. When one
//!   doesn't, the chain has no cap of its own (that link runs uncapped, as
//!   it would on its own) and the other links keep their own caps.
//! - **A link's cap:** its flow's `max_cost`, but never more than what is
//!   left of the chain's cap. So a cheap investigator's small cap is that
//!   link's cap, not the whole chain's.
//! - A link with a cap of its own counts against it alone while it runs;
//!   what it spent is added to the chain's spend when it finishes.

use std::sync::Arc;

use anyhow::{bail, Result};

use crate::catalog::Flow;
use crate::cli::FlowArgs;
use crate::exec::budget::{self, Budget};
use crate::usage::Usage;

pub struct Costs {
    /// The chain's own cap (`None`: uncapped).
    chain: Option<Arc<Budget>>,
    /// Each link's own cap (its flow's `max_cost`).
    links: Vec<Option<f64>>,
    raise: Option<f64>,
    quiet: bool,
}

impl Costs {
    pub fn new(args: &FlowArgs, flows: &[&Flow]) -> Result<Costs> {
        let links: Vec<Option<f64>> = flows.iter().map(|f| f.max_cost).collect();
        for (i, (cap, flow)) in links.iter().zip(flows).enumerate() {
            if let Some(c) = cap.filter(|c| !(*c > 0.0 && c.is_finite())) {
                bail!(
                    "link {} ({}) has \"max_cost\": {c} — a cost cap must be more than $0",
                    i + 1,
                    flow.name
                );
            }
        }
        let sum = links
            .iter()
            .try_fold(0.0, |acc, c| c.map(|c| acc + c))
            .filter(|_| !links.is_empty());
        let cap = args.max_cost.or(sum);
        // `--raise-cost` needs a cap somewhere: the chain's, or a link's.
        let raise = match (cap, links.iter().any(Option::is_some)) {
            (None, true) => None,
            _ => args.raise_cost,
        };
        let chain = budget::from_options(cap, None, raise, args.json)?;
        Ok(Costs {
            chain,
            links,
            raise: args.raise_cost,
            quiet: args.json,
        })
    }

    /// The budget link `i` runs under: its own cap when that is the tighter
    /// one, else the chain's.
    pub fn for_link(&self, i: usize) -> Option<Arc<Budget>> {
        match (self.links.get(i).copied().flatten(), &self.chain) {
            (None, chain) => chain.clone(),
            (Some(own), Some(chain)) if own >= chain.remaining() => Some(chain.clone()),
            (Some(own), _) => Some(Budget::new(own, self.raise, self.quiet)),
        }
    }

    /// A link that ran under `used` spent `usage`: count it against the
    /// chain's cap too, when the link had a cap of its own.
    pub fn spent(&self, used: Option<&Arc<Budget>>, usage: &Usage) {
        if let (Some(chain), Some(used), Some(_)) = (&self.chain, used, usage.cost_usd) {
            if !Arc::ptr_eq(chain, used) {
                chain.add(usage, "");
            }
        }
    }
}
