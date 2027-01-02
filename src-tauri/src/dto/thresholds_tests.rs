use super::*;
use crate::dto::checks::{check_opt_text, check_text, unique};

fn ref_condition_input(c: &ThresholdConditionInput) -> Result<(), String> {
    check_text("metric", &c.metric, 1, MAX_METRIC)?;
    check_text("operator", &c.operator, 1, 10)?;
    if !OPERATORS.contains(&c.operator.as_str()) {
        return Err("operator must be one of >, >=, <, <=, ==, between".into());
    }
    if !finite(c.value) {
        return Err("value must be finite".into());
    }
    match (c.operator.as_str(), c.upper) {
        ("between", None) => Err("between requires an upper value at least as large".into()),
        ("between", Some(u)) if !finite(u) || u < c.value => {
            Err("between requires an upper value at least as large".into())
        }
        (other, Some(_)) if other != "between" => {
            Err("upper is only valid with the between operator".into())
        }
        _ => Ok(()),
    }
}

fn ref_definition(d: &ThresholdDefinition) -> Result<(), String> {
    check_text("name", &d.name, 1, MAX_NAME)?;
    if !(1..=MAX_CONDITIONS).contains(&d.conditions.len()) {
        return Err("conditions must hold 1 to 3 conditions".into());
    }
    for c in &d.conditions {
        check_text("metric", &c.metric, 1, MAX_METRIC)?;
        check_text("units", &c.units, 0, 40)?;
        ref_condition_input(&ThresholdConditionInput {
            metric: c.metric.clone(),
            operator: c.operator.clone(),
            value: c.value,
            upper: c.upper,
        })?;
    }
    let metrics: Vec<String> = d.conditions.iter().map(|c| c.metric.clone()).collect();
    unique(&metrics, "definition metrics")
}

fn ref_eval(e: &ThresholdEvaluation) -> Result<(), String> {
    ref_definition(&e.definition)?;
    check_text("definitionSummary", &e.definition_summary, 1, 300)?;
    match &e.valid_time {
        None => {}
        Some(text) if (10..=40).contains(&text.chars().count()) && text.is_ascii() => {}
        Some(_) => return Err("validTime must be an RFC 3339 time".into()),
    }
    check_text("agreement", &e.agreement, 1, 40)?;
    check_text("coverage", &e.coverage, 1, 40)?;
    check_text("label", &e.label, 1, 120)?;
    if !e.reconciles {
        return Err("the reported counts must reconcile".into());
    }
    if !(2..=MAX_MEMBERS).contains(&(e.requested_member_count as usize)) {
        return Err("requestedMemberCount must be 2 to 32".into());
    }
    if e.members.len() != e.requested_member_count as usize {
        return Err("every requested member keeps one row".into());
    }
    let labels: Vec<String> = e.members.iter().map(|m| m.member.clone()).collect();
    unique(&labels, "members")?;
    for m in &e.members {
        check_text("member", &m.member, 1, 16)?;
        check_text("stateLabel", &m.state_label, 1, 80)?;
        check_opt_text("reason", m.reason.as_ref(), 300)?;
        if !STATES.contains(&m.state.as_str()) {
            return Err("state must be one of the seven member states".into());
        }
        let verdict = matches!(m.state.as_str(), "qualifying" | "nonqualifying");
        if m.usable != verdict {
            return Err("only a qualifying or nonqualifying member is usable".into());
        }
        if m.satisfied != m.usable.then_some(m.state == "qualifying") {
            return Err("the verdict must match the member state".into());
        }
        if m.state == "not_loaded" && (m.loaded || m.usable) {
            return Err("a member that never loaded reports neither".into());
        }
        for (k, v) in &m.values {
            check_text("values key", k, 1, MAX_METRIC)?;
            if v.is_some_and(|x| !x.is_finite()) {
                return Err("a member value must be finite when present".into());
            }
        }
    }
    let cnt = |f: fn(&ThresholdMember) -> bool| e.members.iter().filter(|m| f(m)).count() as u32;
    let (loaded, usable, q, nq, lu, nl, ne) = (
        cnt(|m| m.loaded),
        cnt(|m| m.usable),
        cnt(|m| m.satisfied == Some(true)),
        cnt(|m| m.satisfied == Some(false)),
        cnt(|m| m.loaded && !m.usable),
        cnt(|m| m.state == "not_loaded"),
        cnt(|m| m.state == "not_evaluated"),
    );
    if e.loaded_member_count != loaded
        || e.usable_member_count != usable
        || e.qualifying_member_count != q
        || e.nonqualifying_member_count != nq
        || e.loaded_unusable_member_count != lu
        || e.not_loaded_member_count != nl
        || e.not_evaluated_member_count != ne
    {
        return Err("a reported count disagrees with the member rows".into());
    }
    if q + nq != usable {
        return Err("the usable members split into qualifying and nonqualifying".into());
    }
    if usable + lu != loaded {
        return Err("the loaded members split into usable and unusable".into());
    }
    if q + nq + lu + nl != e.requested_member_count {
        return Err("the four terminal groups must partition the request".into());
    }
    if e.resolved_member_count.checked_add(ne) != Some(e.requested_member_count) {
        return Err("resolved and not-evaluated must partition the request".into());
    }
    let agreement = (usable > 0).then(|| q as f64 / usable as f64);
    let coverage = usable as f64 / e.requested_member_count as f64;
    if e.agreement_fraction != agreement || e.requested_coverage != Some(coverage) {
        return Err("the fraction must match the member counts".into());
    }
    let wanted: std::collections::BTreeSet<&str> = e
        .definition
        .conditions
        .iter()
        .map(|c| c.metric.as_str())
        .collect();
    for m in &e.members {
        let got: std::collections::BTreeSet<&str> = m.values.keys().map(String::as_str).collect();
        if got != wanted {
            return Err("a member row carries the definition's diagnostics".into());
        }
    }
    Ok(())
}

fn sample_eval(members_count: usize) -> ThresholdEvaluation {
    let members = (0..members_count)
        .map(|i| {
            let mut values = BTreeMap::new();
            values.insert("sbcape".into(), Some(1200.0 + i as f64 * 25.0));
            values.insert("srh01".into(), Some(150.0 + i as f64));
            values.insert("stp".into(), Some(1.5 + (i % 3) as f64));
            let ok = i % 2 == 0;
            ThresholdMember {
                member: format!("mem{i:02}"),
                loaded: true,
                usable: true,
                satisfied: Some(ok),
                state: if ok { "qualifying" } else { "nonqualifying" }.into(),
                state_label: "Evaluated".into(),
                values,
                reason: Some("Δθe profile within bounds".into()),
            }
        })
        .collect();
    let q = members_count.div_ceil(2) as u32;
    let nq = (members_count / 2) as u32;
    ThresholdEvaluation {
        definition: ThresholdDefinition {
            name: "Supercell Δθe Gate".into(),
            conditions: vec![
                ThresholdCondition {
                    metric: "stp".into(),
                    operator: ">=".into(),
                    value: 1.0,
                    upper: None,
                    units: "".into(),
                },
                ThresholdCondition {
                    metric: "sbcape".into(),
                    operator: "between".into(),
                    value: 500.0,
                    upper: Some(5000.0),
                    units: "J/kg".into(),
                },
                ThresholdCondition {
                    metric: "srh01".into(),
                    operator: ">".into(),
                    value: 100.0,
                    upper: None,
                    units: "m²/s²".into(),
                },
            ],
        },
        definition_summary: "STP >= 1 and SBCAPE in [500, 5000] J/kg and 0-1 km SRH > 100 m²/s²"
            .into(),
        valid_time: Some("2026-12-17T18:00:00Z".into()),
        requested_member_count: members_count as u32,
        loaded_member_count: members_count as u32,
        usable_member_count: members_count as u32,
        qualifying_member_count: q,
        nonqualifying_member_count: nq,
        loaded_unusable_member_count: 0,
        not_loaded_member_count: 0,
        resolved_member_count: members_count as u32,
        not_evaluated_member_count: 0,
        agreement_fraction: Some(q as f64 / members_count as f64),
        agreement: "Half agree".into(),
        requested_coverage: Some(1.0),
        coverage: "Full coverage".into(),
        reconciles: true,
        cancelled: false,
        label: "Test".into(),
        members,
    }
}

#[test]
fn threshold_verdicts_must_match_each_row_even_when_totals_are_unchanged() {
    let mut e = sample_eval(2);
    e.members[0].satisfied = Some(false);
    e.members[1].satisfied = Some(true);
    assert!(e.validate().is_err());
}

#[test]
fn threshold_fractions_must_match_the_member_counts() {
    let mut e = sample_eval(3);
    e.agreement_fraction = Some(0.5);
    assert!(e.validate().is_err());
    e.agreement_fraction = Some(2.0 / 3.0);
    e.requested_coverage = Some(0.5);
    assert!(e.validate().is_err());
}

#[test]
fn cancelled_thresholds_do_not_overflow_on_an_invalid_resolved_count() {
    let mut e = sample_eval(2);
    for member in &mut e.members {
        member.state = "not_evaluated".into();
        member.usable = false;
        member.satisfied = None;
    }
    e.cancelled = true;
    e.not_evaluated_member_count = 2;
    e.loaded_unusable_member_count = 2;
    e.usable_member_count = 0;
    e.qualifying_member_count = 0;
    e.nonqualifying_member_count = 0;
    e.agreement_fraction = None;
    e.requested_coverage = Some(0.0);
    e.resolved_member_count = 0;
    e.validate().unwrap();
    e.resolved_member_count = u32::MAX;
    assert!(e.validate().is_err());
}

#[test]
fn parity_threshold_validation_errors_and_precedence() {
    let mut e = sample_eval(4);
    assert_eq!(e.validate(), ref_eval(&e));

    // Duplicate member must fail before invalid member field error.
    let mut dup = e.clone();
    dup.members[1].member = dup.members[0].member.clone();
    dup.members[1].state = "bogus".into();
    assert_eq!(dup.validate(), ref_eval(&dup));

    let mut dup_m = e.clone();
    dup_m.definition.conditions[2].metric = dup_m.definition.conditions[0].metric.clone();
    assert_eq!(dup_m.validate(), ref_eval(&dup_m));
    let inp = dup_m.definition.to_input();
    assert!(inp.validate().is_err());

    // Wrong diagnostic key set (same count substitution, missing key, extra key).
    let mut wrong_k = e.clone();
    wrong_k.members[2].values.remove("stp");
    wrong_k.members[2].values.insert("cin".into(), Some(-50.0));
    assert_eq!(wrong_k.validate(), ref_eval(&wrong_k));

    let mut missing_k = e.clone();
    missing_k.members[2].values.remove("stp");
    assert_eq!(missing_k.validate(), ref_eval(&missing_k));

    let mut extra_k = e.clone();
    extra_k.members[2].values.insert("cin".into(), Some(-50.0));
    assert_eq!(extra_k.validate(), ref_eval(&extra_k));

    // Non-ASCII valid_time, NaN/VALUE_BOUND checks.
    e.valid_time = Some("2026-12-17T18:00:00é".into());
    assert_eq!(e.validate(), ref_eval(&e));
    e.valid_time = Some("2026-12-17T18:00:00Z".into());
    e.definition.conditions[0].value = f64::NAN;
    assert_eq!(e.validate(), ref_eval(&e));
    e.definition.conditions[0].value = -0.0;
    assert_eq!(e.validate(), ref_eval(&e));

    // Exercise all 7 STATES in one payload and fused-tally error parity.
    let mut seven = sample_eval(7);
    let specs = [
        ("qualifying", true, true, Some(true)),
        ("nonqualifying", true, true, Some(false)),
        ("unusable", true, false, None),
        ("no_profile", true, false, None),
        ("failed", true, false, None),
        ("not_loaded", false, false, None),
        ("not_evaluated", true, false, None),
    ];
    for (m, &(st, ld, us, sat)) in seven.members.iter_mut().zip(&specs) {
        m.state = st.into();
        m.loaded = ld;
        m.usable = us;
        m.satisfied = sat;
    }
    seven.loaded_member_count = 6;
    seven.usable_member_count = 2;
    seven.qualifying_member_count = 1;
    seven.nonqualifying_member_count = 1;
    seven.loaded_unusable_member_count = 4;
    seven.not_loaded_member_count = 1;
    seven.resolved_member_count = 6;
    seven.not_evaluated_member_count = 1;
    seven.agreement_fraction = Some(0.5);
    seven.requested_coverage = Some(2.0 / 7.0);
    assert_eq!(seven.validate(), Ok(()));
    assert_eq!(seven.validate(), ref_eval(&seven));

    let mut bad_tally = seven.clone();
    bad_tally.loaded_unusable_member_count = 3;
    assert_eq!(bad_tally.validate(), ref_eval(&bad_tally));
    let mut bad_ne = seven.clone();
    bad_ne.not_evaluated_member_count = 0;
    assert_eq!(bad_ne.validate(), ref_eval(&bad_ne));
    seven.members[5].loaded = true;
    assert_eq!(seven.validate(), ref_eval(&seven));
}
