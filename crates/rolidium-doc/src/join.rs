// Copyright (c) 2026 Rolid spol. s r.o.
// SPDX-License-Identifier: AGPL-3.0-only
//! Add: the one place where a new volume is joined to the bodies it shares a face with or overlaps (D172). Pull of a region (both with and without a body under the sketch, and so
//! several regions at once), Revolve, Loft and Sweep as commands and as links all go through here; a pull of a face of a body (the kernel joins the prism of the face itself) and
//! Combine (which asks for a tolerance) do not.

use crate::{auto_name, log_tool, remap_features, Body, BodyId, DocError, State};
use rolidium_kernel::{BooleanOp, Contact, History, Joined, KernelError, Solid};

/// What [`add_to_bodies`] did.
pub(crate) struct Added {
    /// The body that holds the new volume now: the first target it joined, or a new body.
    pub body: BodyId,
    /// The history of the merge, when the volume joined exactly one body.
    pub history: Option<History>,
    /// What the status line says: why the volume stays a body of its own, or the tolerance a merge needed.
    pub notice: Option<String>,
}

/// What the status line says when a new volume stays a body of its own beside a body: what the two really share, as measured.
pub fn separate_text(c: Contact) -> String {
    match c {
        Contact::Face { gap } if gap <= 1e-6 => {
            "The new volume shares a face with the body, but the two could not be made into one solid, so it stays a separate body".to_string()
        }
        Contact::Face { gap } => format!(
            "The new volume lies on a face of the body with a gap of {gap:.5} mm and the two could not be made into one solid, so it stays a separate body"
        ),
        Contact::Edge => "The new volume touches the body only along an edge, so it stays a separate body. Pull it so that it shares a face with the body: then it joins".to_string(),
        Contact::Point => "The new volume touches the body only at a point, so it stays a separate body. Pull it so that it shares a face with the body: then it joins".to_string(),
        Contact::Apart { gap } => {
            format!("The new volume does not touch the body (it is {gap:.4} mm away), so it stays a separate body")
        }
    }
}

/// The text for a merge that needed a tolerance: information, not an error, the value to two significant digits (0.0004 mm, not 0.00040) (D175).
pub fn tolerance_text(t: f64) -> String {
    format!(
        "Joined with a tolerance of {} mm: the faces did not lie exactly on each other",
        significant(t)
    )
}

/// `v` to two significant digits without the trailing zeros: 0.00042, 0.0004, 0.015.
pub fn significant(v: f64) -> String {
    if !(v.is_finite() && v > 0.0) {
        return "0".to_string();
    }
    let places = (1 - v.log10().floor() as i32).clamp(0, 12) as usize;
    let s = format!("{v:.places$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// Joins `tool` to the bodies `targets`, in order, into one body: the first one it joins keeps the result, every later one it joins is taken into it and removed. A
/// target it neither shares a face with nor overlaps is left as it is. When it joins none, `tool` becomes a new body (`name`, id `next_id`) and the notice says what it
/// shares with the first target. Only solid bodies are targets (an id of a mesh is skipped).
pub(crate) fn add_to_bodies(
    st: &mut State,
    targets: &[BodyId],
    tool: Solid,
    name: &str,
    next_id: u64,
) -> Result<Added, DocError> {
    let mut acc = tool.clone();
    let mut joined: Vec<BodyId> = Vec::new();
    let mut first_history = None;
    let mut first_contact = None;
    let mut tolerance: Option<f64> = None;
    for t in targets {
        let Some(pos) = st.bodies.iter().position(|b| b.id == *t) else {
            continue;
        };
        if joined.contains(t) {
            continue;
        }
        match st.bodies[pos].solid.join(&acc)? {
            Joined::One {
                result,
                tolerance: tol,
            } => {
                if joined.is_empty() {
                    first_history = Some(result.history);
                }
                acc = result.solid;
                joined.push(*t);
                if let Some(x) = tol {
                    tolerance = Some(tolerance.map_or(x, |y: f64| y.max(x)));
                }
            }
            Joined::Separate(c) => {
                if first_contact.is_none() {
                    first_contact = Some(c);
                }
            }
        }
    }
    let Some(&first) = joined.first() else {
        // a body of its own: the status says truthfully what it shares with the body it was meant for
        st.body_counter += 1;
        let name = auto_name(st, &tool, name);
        st.bodies.push(Body {
            id: next_id,
            name,
            solid: tool,
            color: [0.72, 0.76, 0.82],
            visible: true,
            features: Vec::new(),
            material: None,
        });
        return Ok(Added {
            body: next_id,
            history: None,
            notice: first_contact.map(separate_text),
        });
    };
    let pos = st
        .bodies
        .iter()
        .position(|b| b.id == first)
        .ok_or(DocError::TargetGone)?;
    let before = st.bodies[pos].solid.volume()?;
    if joined.len() == 1 && (acc.volume()? - before).abs() < 1e-9 {
        return Err(KernelError::Invalid(
            "There is nothing to add here: the new volume lies entirely inside the body".into(),
        )
        .into());
    }
    let single = joined.len() == 1;
    if single {
        if let Some(h) = &first_history {
            remap_features(&mut st.bodies[pos].features, h);
        }
        log_tool(first, &tool, BooleanOp::Fuse);
    } else {
        // several bodies joined: the rounds and chamfers of them cannot be followed any more
        st.bodies[pos].features.clear();
    }
    st.bodies[pos].solid = acc;
    for id in &joined[1..] {
        st.bodies.retain(|b| b.id != *id);
        crate::links::remove_from_groups(st, *id);
    }
    Ok(Added {
        body: first,
        history: if single { first_history } else { None },
        notice: tolerance.map(tolerance_text),
    })
}
