//! Running a chain: each link in turn on what the one before handed
//! over, its findings checked and passed on, the chain recorded as it goes.

use super::*;

/// Run (or, with `--dry-run`, preview) `chain` from `start`.
pub fn execute(
    ws: &Workspace,
    cat: &Catalog,
    chain: &Chain,
    args: &FlowArgs,
    origin: Origin,
    start: Start,
) -> Result<Outcome> {
    if args.per_unit() {
        bail!("--each and --batch aren't supported for chains yet — run the chain once per file instead");
    }
    let flows = check::flows(cat, chain)?;
    let first_input: Vec<String> = match &start.input {
        Some(files) => files.iter().map(|f| f.display().to_string()).collect(),
        None => args.paths.clone(),
    };
    let ahead = check::plan_ahead(
        ws,
        cat,
        chain,
        &flows,
        args,
        start.index,
        &first_input,
        start.input.is_some(),
    )?;
    if args.dry_run {
        if args.json {
            let value = output::dry_run_json(ws, chain, &flows, &ahead, args)?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        } else {
            output::dry_run(ws, chain, &ahead, start.index)?;
        }
        return Ok(Outcome {
            id: None,
            ok: true,
            error: None,
            headline: None,
        });
    }
    for w in &ahead.warnings {
        if !args.json {
            crate::term::warn(w);
        }
    }
    exec::check_depth()?;
    // The chain's cap (what *this* run spends), and each link's own.
    let costs = cost::Costs::new(args, &flows)?;

    let started = Instant::now();
    let mut links: Vec<ChainLink> = chain
        .links
        .iter()
        .enumerate()
        .map(
            |(i, spec)| match start.reused.get(i).filter(|_| i < start.index) {
                Some(prev) => ChainLink {
                    reused: true,
                    usage: Usage::default(),
                    duration_ms: 0,
                    status: "ok".into(),
                    ..prev.clone()
                },
                None => ChainLink {
                    flow: spec.flow.clone(),
                    vars: spec.vars.clone(),
                    brand: spec.brand.clone(),
                    model: spec.model.clone(),
                    dirs: spec.dirs.clone(),
                    check: spec.check.clone(),
                    kat: spec.kat.clone(),
                    session: spec.session,
                    status: "pending".into(),
                    ..ChainLink::default()
                },
            },
        )
        .collect();
    let recorder = Recorder::start(
        &ws.home,
        RunRecord {
            kind: "chain".into(),
            flow: chain.name.clone(),
            description: chain.description.clone(),
            source: history::source_label(origin, |k| std::env::var(k).ok()).into(),
            tags: history::run_tags(&args.tags),
            cwd: cwd(),
            meta: RunMeta {
                saved_chain: chain.saved.clone(),
                var_defaults: args.var_defaults.clone(),
                ..run_meta(args, &args.paths, &args.vars)
            },
            units_total: links.len(),
            chain: links.clone(),
            resumed_from: start.resumed_from.clone(),
            root: start.root.clone(),
            ..RunRecord::default()
        },
    );
    let chain_id = recorder.as_ref().map(Recorder::id);
    // The chain takes live notes for its links (unless its flow says no).
    if let Some(id) = &chain_id {
        let refused = chain
            .saved
            .as_deref()
            .and_then(|n| cat.flow(n))
            .and_then(crate::notes::deliver::refusal);
        crate::notes::deliver::open_run(&history::runs_dir(&ws.home), id, refused);
    }
    // Mark the earlier run as resumed right away: if this one is killed, the
    // earlier run must not look unfinished (and be resumed twice).
    if let (Some(from), Some(id)) = (&start.resumed_from, &chain_id) {
        history::annotate(&ws.home, from, |r| r.resumed_by = Some(id.clone()));
    }
    let out = output::Printer {
        quiet: args.json,
        links: links.len(),
    };
    out.header(chain, chain_id.as_deref(), start.index);

    let mut paths = first_input;
    let mut broken_at = None;
    let mut reports: Vec<Option<Report>> = vec![None; links.len()];
    // A resume's reused links keep the copies of what they handed over in
    // this run's own history folder, so a later resume of this run can still
    // restore them after the earlier run is pruned.
    if let Some(id) = chain_id.as_deref() {
        for (i, link) in links.iter_mut().enumerate().take(start.index) {
            if let Some(copy) = link
                .snapshot
                .as_deref()
                .and_then(|from| check::carry_snapshot(&ws.home, id, i, Path::new(from)))
            {
                link.snapshot = Some(copy);
            }
        }
    }
    // KAT, hand over hand: the last accepted packet stays held while the
    // next link prepares its own (a resume picks up the held one).
    let mut held = findings::resumed(&mut links, start.index, &ws.home, chain_id.as_deref());
    let mut thread: Option<thread::Thread> = None;
    for i in start.index..links.len() {
        let flow = flows[i];
        let spec = &chain.links[i];
        let mut base = link_options(
            args,
            spec,
            &paths,
            i,
            i > start.index || start.input.is_some(),
        );
        // `--note` goes to the first link that runs: link 1, or where a
        // resume starts (its note is the one added for the resume).
        base.note = (i == start.index).then(|| args.note.clone()).flatten();
        base.chain_tools = compose::chain_tools(&flows, &link_brands(ws, args, chain, &flows));
        if let Some(warning) = findings::prepare(&mut base, chain, &flows, i, &held) {
            if !args.json {
                crate::term::warn(&warning);
            }
        }
        links[i].status = "running".into();
        sync(&recorder, &links);
        let link_started = Instant::now();
        let link_started_at = std::time::SystemTime::now();
        let link_budget = costs.for_link(i);
        let ctx = LinkRun {
            budget: link_budget.clone(),
            ws,
            cat,
            args,
            origin,
            chain_id: chain_id.as_deref(),
            chain_recorder: recorder.as_ref(),
            index: i,
            kat_budget: findings::budget(chain, &flows, i),
            continues: spec.session == Some(crate::catalog::flow::LinkSession::Continue),
            thread: thread.as_ref(),
            foreseen: !(ahead.continues[i] || (i == start.index && i > 0)),
        };
        let recheck = start.recheck && i == start.index;
        let outcome = if recheck {
            ctx.recheck(flow, &base)
        } else {
            ctx.run(flow, &base, &out)
        };
        links[i].run_id = outcome.run_id.clone();
        links[i].inputs = outcome
            .inputs
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        links[i].changed = outcome.changed;
        links[i].continued = outcome.continued;
        // The conversation the next link may continue.
        let earlier = thread
            .as_ref()
            .filter(|_| outcome.continued)
            .map(|t| t.said.clone());
        thread = match (&outcome.plan, &outcome.report) {
            (Some(plan), Some(report)) => thread::of(plan, report, earlier.as_deref()),
            _ => None,
        };
        links[i].untouched = outcome.touched == Some(false);
        held.ran(i, outcome.touched);
        links[i].duration_ms = link_started.elapsed().as_millis() as u64;
        links[i].usage = outcome
            .report
            .as_ref()
            .map(|r| r.totals.usage)
            .unwrap_or_default();
        costs.spent(link_budget.as_ref(), &links[i].usage);

        let next = flows.get(i + 1).copied();
        // The chain's `--check` is its final gate: on what the last link
        // hands over, like a link's own `check` (and a recheck).
        let final_check = (i + 1 == links.len())
            .then_some(args.check.as_deref())
            .flatten();
        let checks: Vec<&str> = spec
            .check
            .as_deref()
            .into_iter()
            .chain(final_check.filter(|c| Some(*c) != spec.check.as_deref()))
            .collect();
        let mut verdict = check::verify(flow, &outcome, &checks, next, args.timeout);
        // Re-checked by hand: the link's flow also owes its own `check`,
        // judged as in a normal run (on the link's own inputs).
        if let (true, Some(cmd), Some(plan)) = (recheck, flow.check.as_deref(), &outcome.plan) {
            if verdict.problems.is_empty() {
                let c = exec::flow_check(cmd, plan, args.timeout);
                if !c.ok {
                    // No agent ran: the files were refused, as by a link's
                    // own check (and can be re-checked again).
                    verdict.status = "broken";
                    verdict.problems.push(format!(
                        "{} failed: check `{}` failed{}",
                        flow.name,
                        c.command,
                        c.output
                            .lines()
                            .rev()
                            .map(str::trim)
                            .find(|l| !l.is_empty())
                            .map(|l| format!(": {l}"))
                            .unwrap_or_default()
                    ));
                }
            }
        }
        // KAT: a producing link's findings must pass the gate before they
        // travel; refused or missing ones break the chain here, like a
        // missing output file. When the link already failed (its findings
        // were refused on every attempt), the refusal is still recorded,
        // with the agent's block kept, so it can be looked at.
        let failed_before = !verdict.problems.is_empty();
        // Re-checked by hand: its agent didn't run again, so the findings
        // are the ones it made last time (kept when its check broke the
        // chain), not a missing block.
        let carried = recheck
            .then(|| start.rechecked_findings.clone())
            .flatten()
            .filter(findings::deliverable)
            .map(|rec| findings::carry(rec, &ws.home, chain_id.as_deref(), i));
        if carried.is_some() {
            links[i].findings = carried.clone();
        }
        if let (Some(max_bytes), false) = (
            findings::budget(chain, &flows, i),
            failed_before && outcome.report.is_none(),
        ) {
            let producer = findings::Producer {
                home: &ws.home,
                chain_id: chain_id.as_deref(),
                index: i,
                max_bytes,
                started: link_started_at,
                // Re-checked: no deliverable packet came over, so the block
                // the earlier run kept is gated again (or the link fails).
                earlier: recheck
                    .then_some(start.resumed_from.as_deref())
                    .flatten()
                    .map(|from| (from, start.rechecked_findings.as_ref())),
            };
            let record = carried.unwrap_or_else(|| findings::collect(&producer, &outcome));
            if failed_before {
                let because = verdict
                    .problems
                    .iter()
                    .any(|p| p.contains(crate::exec::FINDINGS_REFUSED));
                // Refused findings are why it failed: kept to look at. Good
                // findings from a link that failed its check (a gate waiting
                // for a person) are kept for `auto resume --recheck`; they
                // don't travel while the chain is broken.
                if (because && record.verdict == "refused")
                    || (!because && findings::deliverable(&record))
                {
                    links[i].findings = Some(record);
                }
            } else {
                if record.claims_dropped > 0 && !args.json {
                    crate::term::warn(&format!(
                        "link {}'s findings lost {} of {} claims to the {} budget — the next link gets the first {} and can read the rest in {}; raise \"max_bytes\" to keep them",
                        i + 1,
                        record.claims_dropped,
                        record.claims + record.claims_dropped,
                        crate::kat::gate::size(record.max_bytes),
                        record.claims,
                        record
                            .file
                            .as_deref()
                            .map(|f| Path::new(f).with_file_name(findings::WHOLE_FILE).display().to_string())
                            .unwrap_or_else(|| "the whole packet".into())
                    ));
                }
                match (record.verdict.as_str(), &record.file) {
                    ("accepted" | "trimmed", Some(file)) => held.step(crate::kat::Held {
                        link: i,
                        file: PathBuf::from(file),
                    }),
                    ("refused", _) => {
                        verdict.status = "broken";
                        verdict.problems.push(format!(
                            "{} {}",
                            crate::exec::FINDINGS_REFUSED,
                            record
                                .notes
                                .first()
                                .map_or("no reason given", String::as_str)
                        ));
                    }
                    _ => {}
                }
                links[i].findings = Some(record);
            }
        }
        links[i].handover = verdict
            .files
            .iter()
            .map(|f| f.display().to_string())
            .collect();
        links[i].problems = verdict.problems.clone();
        links[i].check_ok = verdict.check_ok;
        links[i].status = verdict.status.into();
        if verdict.problems.is_empty() {
            links[i].stamps = verdict
                .files
                .iter()
                .filter_map(|f| FileStamp::of(f))
                .collect();
            links[i].snapshot = chain_id
                .as_deref()
                .and_then(|id| check::snapshot(&ws.home, id, i, &verdict.files));
        }
        reports[i] = outcome.report;
        sync(&recorder, &links);
        if !verdict.problems.is_empty() {
            broken_at = Some(i);
            for later in &mut links[i + 1..] {
                later.status = "skipped".into();
            }
            break;
        }
        out.handover(&links, i, next.map(|n| n.name.as_str()));
        paths = links[i].handover.clone();
    }

    let ok = broken_at.is_none();
    let usage = total_usage(&links);
    let headline = broken_at.map(|i| {
        format!(
            "broken at link {} of {} ({})",
            i + 1,
            links.len(),
            links[i].flow
        )
    });
    let error = broken_at
        .zip(headline.as_ref())
        .map(|(i, h)| format!("{h}: {}", links[i].problems.join("; ")));
    if let Some(rec) = &recorder {
        let final_links = links.clone();
        rec.edit(|r| {
            set_progress(r, final_links);
            r.usage = usage;
        });
        rec.complete(ok, error.clone(), None);
    }
    let tags = history::run_tags(&args.tags);
    let mut report = output::report(
        chain,
        chain_id.clone(),
        &start,
        broken_at,
        links,
        reports,
        started,
        usage,
        &tags,
    );
    report.live_notes = recorder
        .as_ref()
        .map(Recorder::live_notes)
        .unwrap_or_default();
    out.finish(&report, args)?;
    Ok(Outcome {
        id: chain_id,
        ok,
        error,
        // With --json nothing was printed: the error keeps the reason.
        headline: headline.filter(|_| !args.json),
    })
}

/// The run options of link `i`: its input files, the chain's options, and
/// the link's own `vars`/`brand`/`model`. `--note` goes to the first link;
/// `--check` is the chain's final gate, so only the last link runs it.
pub(super) fn link_options(
    args: &FlowArgs,
    spec: &LinkSpec,
    paths: &[String],
    i: usize,
    literal_input: bool,
) -> RunOptions {
    // `--var` values are used as written; the link's own `vars` (they win
    // over `--var`) and the chain's defaults are filled in like the flow's
    // own defaults, so `{{cwd}}` or `{{path}}` there works for this link.
    let vars: Vec<(String, String)> = args
        .vars
        .iter()
        .filter(|(k, _)| !spec.vars.contains_key(k))
        .cloned()
        .collect();
    let mut defaults: Vec<compose::VarDefault> = args
        .var_defaults
        .iter()
        .filter(|d| !spec.vars.contains_key(&d.name) && !vars.iter().any(|(k, _)| *k == d.name))
        .cloned()
        .collect();
    defaults.extend(spec.vars.iter().map(|(k, v)| {
        compose::VarDefault {
            name: k.clone(),
            value: v.clone(),
            // The chain's own declaration of the name, if any.
            path: args
                .var_defaults
                .iter()
                .find(|d| d.name == *k)
                .and_then(|d| d.path),
        }
    }));
    RunOptions {
        session: None,
        paths: paths.to_vec(),
        // Handed-over files (and a resume's inputs) are exact paths.
        literal: i > 0 || literal_input,
        vars,
        defaults,
        brand: args.brand.clone().or_else(|| spec.brand.clone()),
        model: args.model.clone().or_else(|| spec.model.clone()),
        autonomy: args.autonomy,
        note: if i == 0 { args.note.clone() } else { None },
        passthrough: args.passthrough.clone(),
        // The chain's folders (`--dir`, `--read-dir`, its own `dirs`), plus
        // this link's.
        dirs: {
            let mut dirs = dirspec::from_flags(&args.dirs, &args.read_dirs);
            for d in &spec.dirs {
                dirspec::merge(&mut dirs, d);
            }
            dirs
        },
        workdir: None,
        // Set per link by `findings` (a packet for this link, or the
        // instructions to make one).
        kat_produce: None,
        kat_findings: None,
        kat_update: None,
        chain_tools: None,
        max_cost: args.max_cost,
        continues: None,
    }
}
