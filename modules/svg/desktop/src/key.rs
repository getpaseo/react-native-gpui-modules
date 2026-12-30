//! The cache key of a drawing: what decides its pixels, hashed in place.
//!
//! The document string is the expensive part of a render, so a lookup never
//! builds it: the key is a structural hash of the node, its props and its
//! children (the resolved colours are props), the frame's size and the scale.
//! A position is not part of it, so identical icons at different places share
//! one raster.
//!
//! Each mounted `RNSVGSvgView` keeps its last computed key alongside the
//! pre-order list of `(child_count, props, component)` entries it hashed. Holding
//! a strong `Arc<Value>` clone per node prevents allocator address reuse, so a
//! position-only scroll frame verifies the tree with pointer comparisons and
//! skips JSON traversal and hashing entirely.

use react_native_gpui::extensions::ComponentNode;
use rn_gpui_sys::ffi::RectF;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

/// Deterministic 128-bit hash of everything that affects a drawing's pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(u64, u64);

const S0: u64 = 0xa076_1d64_78bd_642f;
const S1: u64 = 0xe703_7ed1_a0b4_28db;
const S2: u64 = 0x8ebc_6af0_9c88_c6e3;
const S3: u64 = 0x5899_65cc_7537_4cc3;

#[inline]
fn mum(a: u64, b: u64) -> u64 {
    let wide = u128::from(a).wrapping_mul(u128::from(b));
    (wide as u64) ^ ((wide >> 64) as u64)
}

/// Fast deterministic two-lane 128-bit hasher built on `u128` widening
/// multiplies, avoiding double `SipHash-1-3` overhead on cache misses while
/// keeping full 128-bit collision resistance.
struct Hash128 {
    h0: u64,
    h1: u64,
    len: u64,
}

impl Hash128 {
    fn new() -> Self {
        Self {
            h0: S0,
            h1: S1,
            len: 0,
        }
    }

    #[inline]
    fn write_u8(&mut self, byte: u8) {
        self.write_u64(u64::from(byte));
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.write_u64(u64::from(value));
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.len = self.len.wrapping_add(1);
        let a = mum(self.h0 ^ value, S2);
        let b = mum(self.h1 ^ value, S3);
        self.h0 = a ^ b.rotate_left(29);
        self.h1 = b ^ a.rotate_left(37);
    }

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            self.write_u64(u64::from_le_bytes(chunk.try_into().unwrap()));
        }
        let rem = chunks.remainder();
        if !rem.is_empty() {
            let mut tail = [0u8; 8];
            tail[..rem.len()].copy_from_slice(rem);
            self.write_u64(u64::from_le_bytes(tail));
        }
        self.write_u64(bytes.len() as u64);
    }

    fn finish(self) -> Key {
        let k0 = mum(self.h0 ^ S0, self.h1 ^ self.len ^ S2);
        let k1 = mum(self.h1 ^ S1, self.h0 ^ self.len ^ S3);
        Key(k0, k1)
    }
}

fn hash_value(input: &Value, hasher: &mut Hash128) {
    match input {
        Value::Null => hasher.write_u8(0),
        Value::Bool(flag) => {
            hasher.write_u8(1);
            hasher.write_u8(u8::from(*flag));
        }
        Value::Number(number) => {
            hasher.write_u8(2);
            hasher.write_u64(number.as_f64().unwrap_or(f64::NAN).to_bits());
        }
        Value::String(text) => {
            hasher.write_u8(3);
            hasher.write_bytes(text.as_bytes());
        }
        Value::Array(items) => {
            hasher.write_u8(4);
            hasher.write_usize(items.len());
            for item in items {
                hash_value(item, hasher);
            }
        }
        Value::Object(entries) => {
            hasher.write_u8(5);
            hasher.write_usize(entries.len());
            for (name, entry) in entries {
                hasher.write_bytes(name.as_bytes());
                hash_value(entry, hasher);
            }
        }
    }
}

#[cfg(test)]
fn hash_node(node: &ComponentNode, hasher: &mut Hash128) {
    hasher.write_bytes(node.component.as_bytes());
    hash_value(&node.props, hasher);
    hasher.write_usize(node.children.len());
    for child in &node.children {
        hash_node(child, hasher);
    }
}

#[cfg(test)]
pub fn node_key(root: &ComponentNode, frame: RectF, scale: f32) -> Key {
    let mut hasher = Hash128::new();
    hash_node(root, &mut hasher);
    hasher.write_u32(frame.w.to_bits());
    hasher.write_u32(frame.h.to_bits());
    hasher.write_u32(scale.to_bits());
    hasher.finish()
}

struct CachedNode {
    component: String,
    props: Arc<Value>,
    child_count: usize,
}

struct CachedKey {
    width_bits: u32,
    height_bits: u32,
    scale_bits: u32,
    nodes: Vec<CachedNode>,
    key: Key,
}

impl CachedKey {
    fn matches(
        &self,
        root: &ComponentNode,
        width_bits: u32,
        height_bits: u32,
        scale_bits: u32,
    ) -> bool {
        if self.width_bits != width_bits
            || self.height_bits != height_bits
            || self.scale_bits != scale_bits
        {
            return false;
        }
        let mut index = 0;
        matches_node(root, &self.nodes, &mut index) && index == self.nodes.len()
    }
}

fn matches_node(node: &ComponentNode, cached: &[CachedNode], index: &mut usize) -> bool {
    let Some(entry) = cached.get(*index) else {
        return false;
    };
    *index += 1;
    if entry.child_count != node.children.len()
        || !Arc::ptr_eq(&entry.props, &node.props)
        || entry.component != node.component
    {
        return false;
    }
    node.children
        .iter()
        .all(|child| matches_node(child, cached, index))
}

fn hash_and_record(node: &ComponentNode, hasher: &mut Hash128, recorded: &mut Vec<CachedNode>) {
    recorded.push(CachedNode {
        component: node.component.clone(),
        props: node.props.clone(),
        child_count: node.children.len(),
    });
    hasher.write_bytes(node.component.as_bytes());
    hash_value(&node.props, hasher);
    hasher.write_usize(node.children.len());
    for child in &node.children {
        hash_and_record(child, hasher, recorded);
    }
}

#[derive(Default)]
pub struct KeyCache {
    entries: HashMap<i32, CachedKey>,
}

impl KeyCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }

    pub fn key_for(&mut self, root: &ComponentNode, frame: RectF, scale: f32) -> Key {
        self.resolve(root, frame, scale).0
    }

    fn resolve(&mut self, root: &ComponentNode, frame: RectF, scale: f32) -> (Key, bool) {
        let width_bits = frame.w.to_bits();
        let height_bits = frame.h.to_bits();
        let scale_bits = scale.to_bits();
        if let Some(entry) = self.entries.get_mut(&root.tag) {
            if entry.matches(root, width_bits, height_bits, scale_bits) {
                return (entry.key, true);
            }
            entry.nodes.clear();
            let mut hasher = Hash128::new();
            hash_and_record(root, &mut hasher, &mut entry.nodes);
            hasher.write_u32(width_bits);
            hasher.write_u32(height_bits);
            hasher.write_u32(scale_bits);
            entry.width_bits = width_bits;
            entry.height_bits = height_bits;
            entry.scale_bits = scale_bits;
            entry.key = hasher.finish();
            return (entry.key, false);
        }
        let mut nodes = Vec::new();
        let mut hasher = Hash128::new();
        hash_and_record(root, &mut hasher, &mut nodes);
        hasher.write_u32(width_bits);
        hasher.write_u32(height_bits);
        hasher.write_u32(scale_bits);
        let key = hasher.finish();
        self.entries.insert(
            root.tag,
            CachedKey {
                width_bits,
                height_bits,
                scale_bits,
                nodes,
                key,
            },
        );
        (key, false)
    }

    pub fn remove(&mut self, tag: i32) -> bool {
        self.entries.remove(&tag).is_some()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    fn shape(props: Value) -> ComponentNode {
        ComponentNode {
            component: "RNSVGPath".into(),
            tag: 1,
            frame: RectF {
                x: 0.0,
                y: 0.0,
                w: 10.0,
                h: 10.0,
            },
            scale: (1.0, 1.0),
            props: Arc::new(props),
            parent: None,
            children: Vec::new(),
        }
    }

    fn svg(color: u32, d: &str) -> ComponentNode {
        let mut root = shape(json!({"color": color, "vbWidth": 24, "vbHeight": 24}));
        root.component = "RNSVGSvgView".into();
        root.children.push(shape(
            json!({"d": d, "fill": {"type": 0, "payload": color}}),
        ));
        root
    }

    const FRAME: RectF = RectF {
        x: 0.0,
        y: 0.0,
        w: 16.0,
        h: 16.0,
    };

    #[test]
    fn the_same_drawing_has_the_same_key_wherever_it_is() {
        let a = node_key(&svg(0xff112233, "M0 0L1 1"), FRAME, 2.0);
        let mut moved = svg(0xff112233, "M0 0L1 1");
        moved.frame.x = 99.0;
        moved.tag = 7;
        assert_eq!(a, node_key(&moved, RectF { x: 40.0, ..FRAME }, 2.0));
        assert_eq!(a, node_key(&svg(0xff112233, "M0 0L1 1"), FRAME, 2.0));
    }

    #[test]
    fn anything_that_changes_the_pixels_changes_the_key() {
        let base = node_key(&svg(0xff112233, "M0 0L1 1"), FRAME, 2.0);
        // A colour, a path, a child, the size and the scale each make a new key.
        assert_ne!(base, node_key(&svg(0xff112234, "M0 0L1 1"), FRAME, 2.0));
        assert_ne!(base, node_key(&svg(0xff112233, "M0 0L1 2"), FRAME, 2.0));
        let mut more = svg(0xff112233, "M0 0L1 1");
        more.children.push(shape(json!({"d": "M1 1"})));
        assert_ne!(base, node_key(&more, FRAME, 2.0));
        assert_ne!(
            base,
            node_key(
                &svg(0xff112233, "M0 0L1 1"),
                RectF { w: 17.0, ..FRAME },
                2.0
            )
        );
        assert_ne!(base, node_key(&svg(0xff112233, "M0 0L1 1"), FRAME, 1.0));
    }

    #[test]
    fn values_of_different_kinds_do_not_collide() {
        let flag = node_key(&shape(json!({"a": true})), FRAME, 1.0);
        let text = node_key(&shape(json!({"a": "true"})), FRAME, 1.0);
        let number = node_key(&shape(json!({"a": 1})), FRAME, 1.0);
        assert_ne!(flag, text);
        assert_ne!(flag, number);
        assert_ne!(
            node_key(&shape(json!({"ab": "c"})), FRAME, 1.0),
            node_key(&shape(json!({"a": "bc"})), FRAME, 1.0)
        );
        assert_ne!(
            node_key(&shape(json!({"s": ""})), FRAME, 1.0),
            node_key(&shape(json!({"s": "\0"})), FRAME, 1.0)
        );
        assert_ne!(
            node_key(&shape(json!({"s": "\0"})), FRAME, 1.0),
            node_key(&shape(json!({"s": "\0\0"})), FRAME, 1.0)
        );
        assert_ne!(
            node_key(&shape(json!({"n": 0.0})), FRAME, 1.0),
            node_key(&shape(json!({"n": -0.0})), FRAME, 1.0)
        );
    }

    #[test]
    fn position_only_scroll_reuses_the_cached_key_without_rehashing() {
        let mut cache = KeyCache::new();
        let mut icon = svg(0xff112233, "M0 0L1 1");
        icon.tag = 10;

        let (first, reused) = cache.resolve(&icon, FRAME, 2.0);
        assert!(!reused);
        assert_eq!(cache.len(), 1);

        // Moving root and child frames during scroll must hit the cached key.
        icon.frame.x = 42.0;
        icon.frame.y = -180.5;
        icon.children[0].frame.x = 3.0;
        icon.children[0].frame.y = 7.0;
        let scrolled_frame = RectF {
            x: 42.0,
            y: -180.5,
            ..FRAME
        };
        let (second, reused) = cache.resolve(&icon, scrolled_frame, 2.0);
        assert!(reused);
        assert_eq!(first, second);
        assert_eq!(second, node_key(&icon, scrolled_frame, 2.0));
    }

    #[test]
    fn mutating_root_child_topology_size_or_scale_invalidates_cached_key() {
        let mut cache = KeyCache::new();
        let mut icon = svg(0xff112233, "M0 0L1 1");
        icon.tag = 20;

        let (base, reused) = cache.resolve(&icon, FRAME, 2.0);
        assert!(!reused);

        // Root prop (color) changed.
        let mut root_changed = icon.clone();
        root_changed.props =
            Arc::new(json!({"color": 0xff445566_u32, "vbWidth": 24, "vbHeight": 24}));
        let (k, reused) = cache.resolve(&root_changed, FRAME, 2.0);
        assert!(!reused);
        assert_ne!(k, base);
        assert_eq!(k, node_key(&root_changed, FRAME, 2.0));
        assert!(cache.resolve(&root_changed, FRAME, 2.0).1);

        // Descendant prop (path d) changed.
        let mut child_changed = root_changed.clone();
        child_changed.children[0].props =
            Arc::new(json!({"d": "M0 0L2 2", "fill": {"type": 0, "payload": 0xff445566_u32}}));
        let (k_child, reused) = cache.resolve(&child_changed, FRAME, 2.0);
        assert!(!reused);
        assert_ne!(k_child, k);
        assert_eq!(k_child, node_key(&child_changed, FRAME, 2.0));

        // Child added.
        let mut added = child_changed.clone();
        added.children.push(shape(json!({"d": "M2 2L3 3"})));
        let (k_added, reused) = cache.resolve(&added, FRAME, 2.0);
        assert!(!reused);
        assert_ne!(k_added, k_child);
        assert_eq!(k_added, node_key(&added, FRAME, 2.0));

        // Topology changed with the same total node count:
        // Svg -> [Path, Path] vs Svg -> [Group -> [Path]]? Build explicit 4-node pair:
        // Tree A: Svg -> [Group -> [B, C]]
        // Tree B: Svg -> [Group -> [B], C]
        let leaf_b = shape(json!({"d": "M0 0L1 0"}));
        let leaf_c = shape(json!({"d": "M0 0L0 1"}));
        let mut group_both = shape(json!({}));
        group_both.component = "RNSVGGroup".into();
        group_both.children = vec![leaf_b.clone(), leaf_c.clone()];
        let mut tree_a = shape(json!({"vbWidth": 24, "vbHeight": 24}));
        tree_a.component = "RNSVGSvgView".into();
        tree_a.tag = 20;
        tree_a.children = vec![group_both];

        let mut group_one = shape(json!({}));
        group_one.component = "RNSVGGroup".into();
        group_one.children = vec![leaf_b];
        let mut tree_b = tree_a.clone();
        tree_b.children = vec![group_one, leaf_c];
        tree_b.children[0].props = tree_a.children[0].props.clone();

        let (k_a, reused) = cache.resolve(&tree_a, FRAME, 2.0);
        assert!(!reused);
        let (k_b, reused) = cache.resolve(&tree_b, FRAME, 2.0);
        assert!(!reused);
        assert_ne!(k_a, k_b);
        assert_eq!(k_b, node_key(&tree_b, FRAME, 2.0));

        // Component renamed with the exact same props Arc.
        let mut renamed = tree_b.clone();
        renamed.children[1].component = "RNSVGRect".into();
        let (k_renamed, reused) = cache.resolve(&renamed, FRAME, 2.0);
        assert!(!reused);
        assert_ne!(k_renamed, k_b);

        // Child removed.
        let mut removed = renamed.clone();
        removed.children.pop();
        let (k_removed, reused) = cache.resolve(&removed, FRAME, 2.0);
        assert!(!reused);
        assert_ne!(k_removed, k_renamed);

        // Frame width changed.
        let wider = RectF { w: 17.0, ..FRAME };
        let (k_wider, reused) = cache.resolve(&removed, wider, 2.0);
        assert!(!reused);
        assert_ne!(k_wider, k_removed);

        // Frame height changed.
        let taller = RectF { h: 18.0, ..wider };
        let (k_taller, reused) = cache.resolve(&removed, taller, 2.0);
        assert!(!reused);
        assert_ne!(k_taller, k_wider);

        // Display scale changed.
        let (k_scale, reused) = cache.resolve(&removed, taller, 1.0);
        assert!(!reused);
        assert_ne!(k_scale, k_taller);
    }

    #[test]
    fn identical_icons_at_different_tags_and_positions_share_one_key() {
        let mut cache = KeyCache::new();
        let mut first_icon = svg(0xff112233, "M0 0L1 1");
        first_icon.tag = 1;
        let mut second_icon = svg(0xff112233, "M0 0L1 1");
        second_icon.tag = 2;
        second_icon.frame.x = 120.0;
        second_icon.frame.y = 340.0;

        let k1 = cache.key_for(&first_icon, FRAME, 2.0);
        let k2 = cache.key_for(
            &second_icon,
            RectF {
                x: 120.0,
                y: 340.0,
                ..FRAME
            },
            2.0,
        );
        assert_eq!(k1, k2);
        assert_eq!(cache.len(), 2);

        // Removing one tag leaves the other tag's cached entry intact.
        assert!(cache.remove(1));
        assert_eq!(cache.len(), 1);
        let (k2_again, reused) = cache.resolve(
            &second_icon,
            RectF {
                x: 200.0,
                y: 500.0,
                ..FRAME
            },
            2.0,
        );
        assert!(reused);
        assert_eq!(k2_again, k1);
    }

    #[test]
    fn removing_a_tag_clears_its_cached_entry_and_releases_props() {
        let mut cache = KeyCache::new();
        let mut icon = svg(0xff112233, "M0 0L1 1");
        icon.tag = 42;
        let root_weak = Arc::downgrade(&icon.props);
        let child_weak = Arc::downgrade(&icon.children[0].props);

        let _ = cache.key_for(&icon, FRAME, 2.0);
        assert_eq!(cache.len(), 1);
        drop(icon);

        // Cached entry holds strong refs until unmounted so addresses cannot be reused.
        assert!(root_weak.upgrade().is_some());
        assert!(child_weak.upgrade().is_some());

        assert!(cache.remove(42));
        assert!(!cache.remove(42));
        assert_eq!(cache.len(), 0);
        assert!(root_weak.upgrade().is_none());
        assert!(child_weak.upgrade().is_none());
    }
}

#[cfg(test)]
pub fn test_key(n: u64) -> Key {
    Key(n, n)
}
