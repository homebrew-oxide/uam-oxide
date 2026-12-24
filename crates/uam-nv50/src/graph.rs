// SPDX-License-Identifier: MIT
// Copyright 2011 Christoph Bumiller

use std::marker::PhantomData;

/// Something that is numbered from 0 and so can be a node of a [`Graph`].
pub trait NodeId: Copy + Eq {
    fn from_index(index: usize) -> Self;
    fn index(self) -> usize;
}

impl NodeId for u32 {
    fn from_index(index: usize) -> Self {
        index as u32
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// How an edge was found in a search from the root. The code that attaches it has to know that.
#[doc(alias = "Graph::Edge::Type")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    Tree,
    Forward,
    Back,
    Cross,
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    origin: u32,
    target: u32,
    kind: EdgeKind,
}

#[derive(Clone, Debug, Default)]
struct Node {
    /// The numbers of the edges. The newest one is at the end and comes first in an iteration.
    out: Vec<u32>,
    incoming: Vec<u32>,
    inserted: bool,
    visited: i32,
    tag: i32,
}

/// A directed graph. The order of the edges of a node is kept, as the order of blocks and with it
/// the order of the code follows from it.
#[derive(Clone, Debug)]
pub struct Graph<I> {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    free_edges: Vec<u32>,
    root: Option<u32>,
    size: usize,
    sequence: i32,
    id: PhantomData<I>,
}

impl<I> Default for Graph<I> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            edges: Vec::new(),
            free_edges: Vec::new(),
            root: None,
            size: 0,
            sequence: 0,
            id: PhantomData,
        }
    }
}

impl<I: NodeId> Graph<I> {
    /// Makes a node that does not belong to the graph before it is inserted or attached.
    pub fn add_node(&mut self) -> I {
        self.nodes.push(Node::default());
        I::from_index(self.nodes.len() - 1)
    }

    /// Adds a node to the graph. The first one is the root.
    pub fn insert(&mut self, node: I) {
        self.root.get_or_insert(node.index() as u32);
        self.nodes[node.index()].inserted = true;
        self.size += 1;
    }

    pub fn root(&self) -> Option<I> {
        self.root.map(|root| I::from_index(root as usize))
    }

    /// How many nodes were inserted.
    #[doc(alias = "getSize")]
    pub fn size(&self) -> usize {
        self.size
    }

    /// Adds an edge in front of the others.
    pub fn attach(&mut self, origin: I, target: I, kind: EdgeKind) {
        let edge = Edge {
            origin: origin.index() as u32,
            target: target.index() as u32,
            kind,
        };
        let number = match self.free_edges.pop() {
            Some(number) => {
                self.edges[number as usize] = edge;
                number
            }
            None => {
                self.edges.push(edge);
                self.edges.len() as u32 - 1
            }
        };
        self.nodes[origin.index()].out.push(number);
        self.nodes[target.index()].incoming.push(number);
        for node in [target, origin] {
            if !self.nodes[node.index()].inserted {
                self.insert(node);
            }
        }
    }

    /// Puts the edges to a node in this order. Returns `false` if it has other edges.
    pub(crate) fn order_incident(&mut self, node: I, order: &[(I, EdgeKind)]) -> bool {
        let mut left = std::mem::take(&mut self.nodes[node.index()].incoming);
        let mut incoming = Vec::with_capacity(left.len());
        for &(origin, kind) in order.iter().rev() {
            let found = left.iter().position(|&edge| {
                let edge = self.edges[edge as usize];
                edge.origin as usize == origin.index() && edge.kind == kind
            });
            incoming.extend(found.map(|at| left.swap_remove(at)));
        }
        let complete = left.is_empty() && incoming.len() == order.len();
        self.nodes[node.index()].incoming = incoming;
        complete
    }

    /// Removes the first edge between two nodes and returns whether there was one.
    pub fn detach(&mut self, origin: I, target: I) -> bool {
        let target = target.index() as u32;
        let out = &self.nodes[origin.index()].out;
        let found = out
            .iter()
            .rev()
            .copied()
            .find(|&edge| self.edges[edge as usize].target == target);
        if let Some(edge) = found {
            self.delete(edge);
        }
        found.is_some()
    }

    fn delete(&mut self, number: u32) {
        let edge = self.edges[number as usize];
        self.nodes[edge.origin as usize]
            .out
            .retain(|&e| e != number);
        self.nodes[edge.target as usize]
            .incoming
            .retain(|&e| e != number);
        self.free_edges.push(number);
    }

    /// Removes all edges of a node and takes it out of the graph.
    pub fn cut(&mut self, node: I) {
        while let Some(&edge) = self.nodes[node.index()].out.last() {
            self.delete(edge);
        }
        while let Some(&edge) = self.nodes[node.index()].incoming.last() {
            self.delete(edge);
        }
        if self.nodes[node.index()].inserted {
            self.nodes[node.index()].inserted = false;
            if self.root == Some(node.index() as u32) {
                self.root = None;
            }
        }
    }

    /// The nodes that the edges of a node lead to, the newest edge first.
    pub fn outgoing(&self, node: I) -> impl DoubleEndedIterator<Item = (I, EdgeKind)> + Clone {
        self.nodes[node.index()].out.iter().rev().map(|&edge| {
            let edge = self.edges[edge as usize];
            (I::from_index(edge.target as usize), edge.kind)
        })
    }

    /// The nodes with an edge to this one, the newest edge first.
    pub fn incident(&self, node: I) -> impl DoubleEndedIterator<Item = (I, EdgeKind)> + Clone {
        self.nodes[node.index()].incoming.iter().rev().map(|&edge| {
            let edge = self.edges[edge as usize];
            (I::from_index(edge.origin as usize), edge.kind)
        })
    }

    pub fn outgoing_count(&self, node: I) -> usize {
        self.nodes[node.index()].out.len()
    }

    pub fn incident_count(&self, node: I) -> usize {
        self.nodes[node.index()].incoming.len()
    }

    /// The number of edges to a node that do not close a loop.
    pub fn incident_count_fwd(&self, node: I) -> usize {
        self.incident(node)
            .filter(|edge| edge.1 != EdgeKind::Back)
            .count()
    }

    /// The origin of the only edge to a node.
    pub fn parent(&self, node: I) -> Option<I> {
        (self.incident_count(node) == 1)
            .then(|| self.incident(node).next())?
            .map(|edge| edge.0)
    }

    /// A number for [`visit`](Self::visit) that no node has.
    pub fn next_sequence(&mut self) -> i32 {
        self.sequence += 1;
        self.sequence
    }

    /// Marks a node and returns whether it did not have this mark yet.
    pub fn visit(&mut self, node: I, sequence: i32) -> bool {
        let visited = &mut self.nodes[node.index()].visited;
        std::mem::replace(visited, sequence) != sequence
    }

    #[doc(alias = "getSequence")]
    pub fn sequence(&self, node: I) -> i32 {
        self.nodes[node.index()].visited
    }

    /// A number for any use. [`cfg_order`](Self::cfg_order) changes it.
    pub fn tag(&self, node: I) -> i32 {
        self.nodes[node.index()].tag
    }

    pub fn set_tag(&mut self, node: I, tag: i32) {
        self.nodes[node.index()].tag = tag;
    }

    /// Whether there is a way from `from` to `node` without back edges that ends at `term`.
    pub fn reachable_by(&mut self, node: I, from: I, term: I) -> bool {
        let sequence = self.next_sequence();
        let mut stack = vec![from];
        while let Some(at) = stack.pop() {
            if at == node {
                return true;
            }
            if at == term {
                continue;
            }
            let targets: Vec<_> = self
                .outgoing(at)
                .filter(|edge| edge.1 != EdgeKind::Back)
                .collect();
            for (target, _) in targets {
                if self.visit(target, sequence) {
                    stack.push(target);
                }
            }
        }
        false
    }

    /// The nodes in the order of a depth-first search, each before or behind its successors.
    #[doc(alias = "iteratorDFS")]
    pub fn dfs(&mut self, preorder: bool) -> Vec<I> {
        let sequence = self.next_sequence();
        let mut order = Vec::with_capacity(self.size);
        let Some(root) = self.root() else {
            return order;
        };
        self.visit(root, sequence);
        if preorder {
            order.push(root);
        }
        // Each entry has the number of edges that are still to be followed.
        let mut stack = vec![(root, self.outgoing_count(root))];
        while let Some((node, left)) = stack.last_mut() {
            let node = *node;
            if *left == 0 {
                if !preorder {
                    order.push(node);
                }
                stack.pop();
                continue;
            }
            *left -= 1;
            let edge = self.nodes[node.index()].out[*left];
            let target = I::from_index(self.edges[edge as usize].target as usize);
            if self.visit(target, sequence) {
                if preorder {
                    order.push(target);
                }
                stack.push((target, self.outgoing_count(target)));
            }
        }
        order
    }

    /// The order of the blocks in the program: a block comes behind all blocks that lead to it
    /// except through a back edge, and the targets of cross edges come last.
    #[doc(alias = "iteratorCFG")]
    pub fn cfg_order(&mut self) -> Vec<I> {
        for node in self.dfs(true) {
            self.set_tag(node, 0);
        }
        let mut order = Vec::with_capacity(self.size);
        let Some(root) = self.root() else {
            return order;
        };
        let sequence = self.next_sequence();
        let mut stack = vec![root];
        let mut cross = Vec::new();
        loop {
            if stack.is_empty() {
                if cross.is_empty() {
                    return order;
                }
                stack.append(&mut cross);
            }
            let Some(node) = stack.pop() else {
                return order;
            };
            if !self.visit(node, sequence) {
                continue;
            }
            self.set_tag(node, 0);
            let edges: Vec<_> = self.outgoing(node).collect();
            for (target, kind) in edges {
                let tag = self.tag(target) + 1;
                match kind {
                    EdgeKind::Tree | EdgeKind::Forward => {
                        self.set_tag(target, tag);
                        if tag as usize == self.incident_count_fwd(target) {
                            stack.push(target);
                        }
                    }
                    EdgeKind::Back => {}
                    EdgeKind::Cross => {
                        self.set_tag(target, tag);
                        if tag == 1 {
                            cross.push(target);
                        }
                    }
                }
            }
            order.push(node);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn order() {
        // A loop (1, 2) behind an if (0) with a break (3).
        let mut g = Graph::<u32>::default();
        let n: Vec<_> = (0..5).map(|_| g.add_node()).collect();
        g.insert(n[0]);
        g.attach(n[0], n[1], EdgeKind::Tree);
        g.attach(n[1], n[2], EdgeKind::Tree);
        g.attach(n[2], n[1], EdgeKind::Back);
        g.attach(n[1], n[3], EdgeKind::Tree);
        g.attach(n[0], n[3], EdgeKind::Forward);
        assert_eq!(g.size(), 4);
        assert_eq!(g.dfs(true), [0, 3, 1, 2]);
        assert_eq!(g.dfs(false), [3, 2, 1, 0]);
        assert_eq!(g.cfg_order(), [0, 1, 2, 3]);
        assert_eq!(g.parent(2), Some(1));
        assert_eq!(g.parent(3), None);
        assert!(g.reachable_by(3, 1, 0));
        assert!(!g.reachable_by(1, 2, 0));
        assert!(g.detach(0, 3) && !g.detach(0, 3));
        assert_eq!(g.incident_count(3), 1);
        g.cut(0);
        assert_eq!(g.root(), None);
        assert_eq!(g.dfs(true), []);
    }
}
