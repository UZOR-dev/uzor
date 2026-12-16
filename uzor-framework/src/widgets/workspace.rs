//! Mount host-owned views in one safe rectangle. Keep the same keys, focus
//! and typed navigation when a split view collapses to a page on a phone.
//! No app discovery, data fetch, or user content is stored by the layout.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use uzor::types::Rect;

/// An application supplies the minimum usable body size including its docks.
/// The frame passed to [Shell::layout] already excludes system insets.
#[derive(Clone, Copy, Debug)]
pub struct Shell {
    /// Minimum width for simultaneous views, excluding the rail.
    pub min_width: f64,
    /// Minimum height to show the full rail.
    pub min_height: f64,
    /// Width of the trailing navigation rail.
    pub rail: f64,
    /// Height of the bottom navigation strip in compact mode.
    pub strip: f64,
}

/// Resolved content and navigation. Use the same [Regions::slot] for paint,
/// pointer hits and automation nodes. Hidden pages have no active rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Regions {
    /// Usable space for the desktop split or the active compact page.
    pub body: Rect,
    /// Navigation strip or rail.
    pub navigation: Rect,
    /// True for a horizontal strip with one visible page.
    pub compact: bool,
}

impl Shell {
    /// Layout is independent of the OS and uses logical coordinates.
    pub fn layout(self, frame: Rect) -> Regions {
        let w = frame.width.max(0.);
        let h = frame.height.max(0.);
        let rail = self.rail.max(0.).min(w);
        let strip = self.strip.max(0.).min(h);
        let compact = w - rail < self.min_width || h < self.min_height;
        let body = Rect {
            x: frame.x, y: frame.y,
            width: if compact { w } else { w - rail },
            height: if compact { h - strip } else { h },
        };
        let navigation = if compact {
            Rect { x: frame.x, y: body.bottom(), width: w, height: strip }
        } else {
            Rect { x: body.right(), y: frame.y, width: rail, height: h }
        };
        Regions { body, navigation, compact }
    }
}

impl Regions {
    /// Partition the strip or rail without cumulative rounding gaps.
    pub fn slot(&self, index: usize, count: usize) -> Option<Rect> {
        if index >= count { return None; }
        let r = self.navigation;
        let edge = |n: usize, extent: f64| (n as f64 / count as f64) * extent;
        Some(if self.compact {
            let at = edge(index, r.width);
            Rect { x: r.x + at, width: edge(index + 1, r.width) - at, ..r }
        } else {
            let at = edge(index, r.height);
            Rect { y: r.y + at, height: edge(index + 1, r.height) - at, ..r }
        })
    }
}

/// A directed link from a currently available object to another view or
/// object. The host resolves the typed intent against the current revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link<K, A> {
    /// A stable, scoped key supplied by the host, never a visual row index.
    pub target: K,
    /// A native host command, never an executable string from a provider.
    pub intent: A,
}

/// Ordered projection of the currently available links. Hosts should include
/// provider, instance and generation in K for a multi-provider workspace.
/// Build from authorized descriptors. Drop withdrawn endpoints via [Self::retain].
#[derive(Clone, Debug)]
pub struct Links<K, A>(BTreeMap<K, Vec<Link<K, A>>>);

impl<K, A> Default for Links<K, A> {
    fn default() -> Self { Self(BTreeMap::new()) }
}

impl<K: Ord, A> Links<K, A> {
    /// Insert or update one edge without changing the order of the other links.
    /// Use a distinct target for each independently actionable view.
    pub fn connect(&mut self, from: K, target: K, intent: A) {
        let edges = self.0.entry(from).or_default();
        if let Some(link) = edges.iter_mut().find(|e| e.target == target) {
            link.intent = intent;
        } else {
            edges.push(Link { target, intent });
        }
    }

    /// Neighbours in the order offered by the producer.
    pub fn outgoing(&self, from: &K) -> &[Link<K, A>] {
        self.0.get(from).map_or(&[], Vec::as_slice)
    }

    /// Resolve again at activation, so a detached target cannot fire an old hit.
    pub fn resolve(&self, from: &K, to: &K) -> Option<&A> {
        self.outgoing(from).iter().find(|e| e.target == *to).map(|e| &e.intent)
    }

    /// Remove links both into and out of withdrawn providers or objects.
    pub fn retain(&mut self, available: impl Fn(&K) -> bool) {
        self.0.retain(|key, edges| {
            edges.retain(|e| available(&e.target));
            available(key) && !edges.is_empty()
        });
    }

    /// Bounded breadth-first traversal for selection propagation. A cycle,
    /// diamond or self-link cannot send feedback to the source. The caller
    /// decides which targets should receive a selection and which need a click.
    pub fn related<'a>(&'a self, from: &'a K, limit: usize) -> Vec<&'a K> {
        let mut seen = BTreeSet::from([from]);
        let mut pending = VecDeque::from([from]);
        let mut result = Vec::new();
        while let Some(node) = pending.pop_front() {
            for link in self.outgoing(node) {
                if result.len() == limit { return result; }
                if seen.insert(&link.target) {
                    pending.push_back(&link.target);
                    result.push(&link.target);
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_and_rotated_frames_keep_navigation_outside_content() {
        let shell = Shell { min_width: 540., min_height: 410., rail: 60., strip: 52. };
        for (w, h, compact) in [(390., 784., true), (784., 390., true),
                                 (600., 410., false), (1191.5, 800., false), (80., 17., true)] {
            let r = shell.layout(Rect { x: 43., y: 29., width: w, height: h });
            assert_eq!(r.compact, compact);
            assert!(r.body.width >= 0. && r.body.height >= 0.);
            let mut last = if compact { 43. } else { 29. };
            for i in 0..5 {
                let b = r.slot(i, 5).unwrap();
                if compact {
                    assert_eq!(r.body.bottom(), b.y);
                    assert!((last - b.x).abs() < 1e-8);
                    last = b.right();
                } else {
                    assert_eq!(r.body.right(), b.x);
                    assert!((last - b.y).abs() < 1e-8);
                    last = b.bottom();
                }
            }
            assert!((last - if compact { w + 43. } else { h + 29. }).abs() < 1e-8);
            assert!(r.slot(0, 0).is_none() && r.slot(5, 5).is_none());
        }
    }

    #[test]
    fn links_survive_reordering_and_expire_in_both_directions() {
        let mut graph = Links::default();
        let a = (1, 0, 7);
        let b = (2, 0, 7);
        let c = (2, 1, 7);
        let d = (3, 0, 8);
        for (from, target) in [(a, b), (a, c), (b, d), (c, d), (d, a), (a, a)] {
            graph.connect(from, target, 1);
        }
        graph.connect(a, b, 2);
        assert_eq!(graph.resolve(&a, &b), Some(&2));
        assert_eq!(graph.related(&a, 10), [&b, &c, &d]);
        assert_eq!(graph.related(&a, 1), [&b]);
        assert!(graph.related(&a, 0).is_empty());
        graph.retain(|k| k.0 != 2);
        assert!(graph.resolve(&a, &b).is_none());
        assert!(graph.resolve(&b, &d).is_none());
        assert!(graph.related(&a, 3).is_empty());
        assert_eq!(graph.resolve(&d, &a), Some(&1));
    }
}
