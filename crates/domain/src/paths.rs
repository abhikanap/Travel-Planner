//! Multi-leg route search for day chains (W04c).
//!
//! When two consecutive stops have no direct route, the schedule builder asks for a path
//! through intermediate places. The rule (000 §4, "W04c decision merged"):
//!
//! - at most [`MAX_LEGS`] legs, each leg a simple route the caller says is usable;
//! - no place is visited twice, and intermediates must be allowed by the caller;
//! - cost is the elapsed minutes the schedule will spend: every leg's buffer + travel time;
//! - ties break on fewer legs, then on the sequence of route IDs (lexicographic), so the same
//!   catalog always gives the same path.
//!
//! The search is pure and generic over the edge function, so leg eligibility (availability,
//! step-free access, departures) stays in one place: the caller's `edge(from, to)`.

use crate::catalog::Route;

/// Longest chain of legs between two consecutive stops.
pub const MAX_LEGS: usize = 3;

/// One shortest path: its legs in travel order with each leg's destination place ID.
#[derive(Debug, Clone, PartialEq)]
pub struct Path<'a> {
    pub legs: Vec<(&'a Route, String)>,
    /// Buffer + travel minutes over all legs.
    pub minutes: i64,
}

impl Path<'_> {
    /// Route IDs in travel order.
    pub fn route_ids(&self) -> Vec<&str> {
        self.legs.iter().map(|(r, _)| r.id.as_str()).collect()
    }
}

/// Shortest path from `from` to `to` with at most `max_legs` legs.
///
/// `nodes` are candidate intermediate place IDs (any order; they are sorted here),
/// `edge(a, b)` returns the usable route between two places (or `None`), and
/// `leg_cost(route)` the minutes a leg consumes. Returns `None` when no path exists.
pub fn shortest_path<'a, E, C>(
    from: &str,
    to: &str,
    nodes: &[&str],
    max_legs: usize,
    edge: E,
    leg_cost: C,
) -> Option<Path<'a>>
where
    E: Fn(&str, &str) -> Option<&'a Route>,
    C: Fn(&Route) -> i64,
{
    if from == to || max_legs == 0 {
        return None;
    }
    let mut mids: Vec<&str> = nodes
        .iter()
        .copied()
        .filter(|n| *n != from && *n != to)
        .collect();
    mids.sort_unstable();
    mids.dedup();

    let mut best: Option<Path<'a>> = None;
    let mut stack: Vec<(&'a Route, String)> = Vec::new();
    let mut visited: Vec<String> = vec![from.to_string()];
    let mut search = Search {
        to,
        mids: &mids,
        edge: &edge,
        cost: &leg_cost,
        stack: &mut stack,
        visited: &mut visited,
        best: &mut best,
    };
    search.dfs(from, max_legs);
    best
}

/// Depth-first enumeration of simple paths (catalogs are small: tens of places).
struct Search<'s, 'a, E, C> {
    to: &'s str,
    mids: &'s [&'s str],
    edge: &'s E,
    cost: &'s C,
    stack: &'s mut Vec<(&'a Route, String)>,
    visited: &'s mut Vec<String>,
    best: &'s mut Option<Path<'a>>,
}

impl<'a, E, C> Search<'_, 'a, E, C>
where
    E: Fn(&str, &str) -> Option<&'a Route>,
    C: Fn(&Route) -> i64,
{
    fn dfs(&mut self, at: &str, left: usize) {
        if let Some(r) = (self.edge)(at, self.to) {
            self.stack.push((r, self.to.to_string()));
            let cand = Path {
                legs: self.stack.clone(),
                minutes: self.stack.iter().map(|(r, _)| (self.cost)(r)).sum(),
            };
            self.stack.pop();
            if self.best.as_ref().is_none_or(|b| better(&cand, b)) {
                *self.best = Some(cand);
            }
        }
        if left <= 1 {
            return;
        }
        for &m in self.mids {
            if self.visited.iter().any(|v| v == m) {
                continue;
            }
            if let Some(r) = (self.edge)(at, m) {
                self.stack.push((r, m.to_string()));
                self.visited.push(m.to_string());
                self.dfs(m, left - 1);
                self.visited.pop();
                self.stack.pop();
            }
        }
    }
}

/// Total order used to pick among equal-cost paths: minutes, then legs, then route IDs.
fn better(a: &Path<'_>, b: &Path<'_>) -> bool {
    (a.minutes, a.legs.len(), a.route_ids()) < (b.minutes, b.legs.len(), b.route_ids())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt(id: &str, a: &str, b: &str, m: i64) -> Route {
        Route {
            id: id.into(),
            from_place: a.into(),
            to_place: b.into(),
            mode: "walk".into(),
            minutes: m,
            step_free: Some(true),
            available: true,
            source_id: None,
            buffer_min: Some(0),
            buffer_note: None,
            unavailable_reason: None,
            ..Route::default()
        }
    }

    fn search<'a>(routes: &'a [Route], from: &str, to: &str, max: usize) -> Option<Path<'a>> {
        let mut nodes: Vec<&str> = routes
            .iter()
            .flat_map(|r| [r.from_place.as_str(), r.to_place.as_str()])
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        shortest_path(
            from,
            to,
            &nodes,
            max,
            |a, b| {
                routes.iter().find(|r| {
                    (r.from_place == a && r.to_place == b) || (r.from_place == b && r.to_place == a)
                })
            },
            |r| r.minutes,
        )
    }

    #[test]
    fn picks_shortest_and_respects_depth() {
        let routes = vec![
            rt("r1", "a", "b", 10),
            rt("r2", "b", "d", 10),
            rt("r3", "a", "c", 5),
            rt("r4", "c", "e", 5),
            rt("r5", "e", "d", 5),
        ];
        let p = search(&routes, "a", "d", 3).unwrap();
        assert_eq!(p.route_ids(), vec!["r3", "r4", "r5"]);
        assert_eq!(p.minutes, 15);
        let p = search(&routes, "a", "d", 2).unwrap();
        assert_eq!(p.route_ids(), vec!["r1", "r2"]);
        assert!(search(&routes, "a", "zz", 3).is_none());
    }

    #[test]
    fn ties_break_on_legs_then_route_id() {
        let routes = vec![
            rt("r-b", "a", "m2", 5),
            rt("r-c", "m2", "d", 5),
            rt("r-a", "a", "m1", 5),
            rt("r-d", "m1", "d", 5),
            rt("r-z", "a", "d", 10),
        ];
        // Direct 10 == two-leg 10: fewer legs wins.
        assert_eq!(
            search(&routes, "a", "d", 3).unwrap().route_ids(),
            vec!["r-z"]
        );
        let no_direct: Vec<Route> = routes.into_iter().filter(|r| r.id != "r-z").collect();
        assert_eq!(
            search(&no_direct, "a", "d", 3).unwrap().route_ids(),
            vec!["r-a", "r-d"]
        );
    }
}
