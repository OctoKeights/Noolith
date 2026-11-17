//! The Huffman trees of the setup header and decoding a token with one: the
//! port of libtheora's `huffdec.c`.

use crate::bitpack::PackBuf;
use crate::{TH_EBADHEADER, TH_NDCT_TOKENS, TH_NHUFFMAN_TABLES};

const OC_NDCT_TOKEN_BITS: i32 = 5;

/// The number of internal tokens associated with each of the spec tokens.
const OC_DCT_TOKEN_MAP_ENTRIES: [u8; TH_NDCT_TOKENS] = [
    1, 1, 1, 4, 8, 1, 1, 8, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 8, 2, 2, 2, 4, 2, 2, 2, 2, 2, 8, 2, 4, 8,
];

/// The map from external spec-defined tokens to internal tokens. It is
/// constructed so that any extra bits read with the original token value can be
/// masked off the least significant bits of its internal token index, and all
/// of the tokens which require additional extra bits are placed at the start of
/// the list, grouped by type.
const OC_DCT_TOKEN_MAP: [u8; TH_NDCT_TOKENS] = [
    15, // OC_DCT_EOB1_TOKEN (0 extra bits)
    16, // OC_DCT_EOB2_TOKEN (0 extra bits)
    17, // OC_DCT_EOB3_TOKEN (0 extra bits)
    88, // OC_DCT_REPEAT_RUN0_TOKEN (2 extra bits)
    80, // OC_DCT_REPEAT_RUN1_TOKEN (3 extra bits)
    1,  // OC_DCT_REPEAT_RUN2_TOKEN (4 extra bits)
    0,  // OC_DCT_REPEAT_RUN3_TOKEN (12 extra bits)
    48, // OC_DCT_SHORT_ZRL_TOKEN (3 extra bits)
    14, // OC_DCT_ZRL_TOKEN (6 extra bits)
    56, // OC_ONE_TOKEN (0 extra bits)
    57, // OC_MINUS_ONE_TOKEN (0 extra bits)
    58, // OC_TWO_TOKEN (0 extra bits)
    59, // OC_MINUS_TWO_TOKEN (0 extra bits)
    60, 62, 64, 66, // OC_DCT_VAL_CAT2 (1 extra bit)
    68, // OC_DCT_VAL_CAT3 (2 extra bits)
    72, // OC_DCT_VAL_CAT4 (3 extra bits)
    2,  // OC_DCT_VAL_CAT5 (4 extra bits)
    4,  // OC_DCT_VAL_CAT6 (5 extra bits)
    6,  // OC_DCT_VAL_CAT7 (6 extra bits)
    8,  // OC_DCT_VAL_CAT8 (10 extra bits)
    18, 20, 22, 24, 26, // OC_DCT_RUN_CAT1A (1 extra bit)
    32, // OC_DCT_RUN_CAT1B (3 extra bits)
    12, // OC_DCT_RUN_CAT1C (4 extra bits)
    28, // OC_DCT_RUN_CAT2A (2 extra bits)
    40, // OC_DCT_RUN_CAT2B (3 extra bits)
];

/// The log_2 of the size a lookup table is allowed to grow to relative to the
/// number of unique nodes it contains.
const OC_HUFF_SLUSH: i32 = 1;

/// A node of the tree as it is unpacked: binary.
#[derive(Clone, Copy, Default)]
struct BiNode {
    /// 0 for a leaf, else 1.
    nbits: u8,
    token: u8,
    depth: u8,
    nodes: [usize; 2],
}

/// A node in the Huffman tree. Instead of storing every branching in the tree,
/// subtrees are collapsed into one node, with a table of size `1<<nbits`
/// pointing directly to its descendants `nbits` levels down, so that more than
/// one bit can be read at a time. A subtree need not be complete to be
/// collapsed: the table then holds a node several times, and the node records
/// its actual depth below its parent, which is the number of bits to advance
/// the stream by after reaching it.
#[derive(Clone, Copy)]
struct HuffNode {
    /// The number of bits of the code needed to descend through this node. 0 is a
    /// leaf.
    nbits: u8,
    /// The value of a token stored in a leaf node.
    token: u8,
    /// The depth of the node, relative to its parent in the collapsed tree.
    depth: u8,
    /// Where the node's `1<<nbits` children begin in the tree's table.
    nodes: u32,
}

/// One Huffman tree: its root is node 0.
#[derive(Clone)]
pub(crate) struct HuffTree {
    nodes: Vec<HuffNode>,
    table: Vec<u32>,
}

/// Unpacks a sub-tree from the given buffer into `binodes[base..base +
/// nbinodes]`. Returns the number of nodes used, or a negative value on error.
fn tree_unpack(opb: &mut PackBuf, binodes: &mut [BiNode], base: usize, nbinodes: i32) -> i32 {
    if nbinodes < 1 {
        return TH_EBADHEADER;
    }
    let mut nused: i32 = 0;
    let bits = opb.read1();
    if opb.bytes_left() < 0 {
        return TH_EBADHEADER;
    }
    if bits == 0 {
        // Read an internal node.
        nused += 1;
        binodes[base].nbits = 1;
        binodes[base].depth = 1;
        binodes[base].nodes[0] = base + nused as usize;
        let mut ret = tree_unpack(opb, binodes, base + nused as usize, nbinodes - nused);
        if ret >= 0 {
            nused += ret;
            binodes[base].nodes[1] = base + nused as usize;
            ret = tree_unpack(opb, binodes, base + nused as usize, nbinodes - nused);
        }
        if ret < 0 {
            return ret;
        }
        nused += ret;
    } else {
        // Read a leaf node.
        let bits = opb.read(OC_NDCT_TOKEN_BITS) as usize;
        if opb.bytes_left() < 0 {
            return TH_EBADHEADER;
        }
        // Find out how many internal tokens we translate this external token into.
        let ntokens = i32::from(OC_DCT_TOKEN_MAP_ENTRIES[bits]);
        if nbinodes < 2 * ntokens - 1 {
            return TH_EBADHEADER;
        }
        // Fill in a complete binary tree pointing to the internal tokens.
        let mut i = 1;
        while i < ntokens {
            let binode = base + nused as usize;
            nused += i;
            for j in 0..i as usize {
                binodes[binode + j].nbits = 1;
                binodes[binode + j].depth = 1;
                binodes[binode + j].nodes[0] = base + nused as usize + 2 * j;
                binodes[binode + j].nodes[1] = base + nused as usize + 2 * j + 1;
            }
            i <<= 1;
        }
        // And now the leaf nodes with those tokens.
        let token = OC_DCT_TOKEN_MAP[bits];
        for i in 0..ntokens {
            let binode = base + nused as usize;
            nused += 1;
            binodes[binode].nbits = 0;
            binodes[binode].depth = 1;
            binodes[binode].token = token + i as u8;
        }
    }
    nused
}

/// The depth of the shortest branch of the given binary sub-tree; 0 for a leaf.
fn tree_mindepth(binodes: &[BiNode], binode: usize) -> i32 {
    if binodes[binode].nbits == 0 {
        return 0;
    }
    let depth0 = tree_mindepth(binodes, binodes[binode].nodes[0]);
    let depth1 = tree_mindepth(binodes, binodes[binode].nodes[1]);
    depth0.min(depth1) + 1
}

/// The number of internal nodes at a given depth, plus the number of leaves at
/// that depth or shallower: the entries a jump table of the given depth would
/// hold.
fn tree_occupancy(binodes: &[BiNode], binode: usize, depth: i32) -> i32 {
    if binodes[binode].nbits == 0 || depth <= 0 {
        1
    } else {
        tree_occupancy(binodes, binodes[binode].nodes[0], depth - 1)
            + tree_occupancy(binodes, binodes[binode].nodes[1], depth - 1)
    }
}

impl HuffTree {
    fn node_init(&mut self, nbits: i32) -> usize {
        let table = self.table.len() as u32;
        if nbits > 0 {
            self.table.resize(self.table.len() + (1usize << nbits), 0);
        }
        self.nodes.push(HuffNode {
            nbits: nbits as u8,
            token: 0,
            depth: 0,
            nodes: table,
        });
        self.nodes.len() - 1
    }

    /// Makes a copy of the given binary tree, as it is.
    fn tree_copy(&mut self, binodes: &[BiNode], binode: usize) -> usize {
        let from = binodes[binode];
        let ret = self.node_init(i32::from(from.nbits));
        self.nodes[ret].depth = from.depth;
        if from.nbits != 0 {
            let nchildren = 1usize << from.nbits;
            let mut i = 0;
            while i < nchildren {
                let child = self.tree_copy(binodes, from.nodes[i]);
                let at = self.nodes[ret].nodes as usize;
                self.table[at + i] = child as u32;
                let inext = i + (1usize << (from.nbits - self.nodes[child].depth));
                i += 1;
                while i < inext {
                    self.table[at + i] = self.table[at + i - 1];
                    i += 1;
                }
            }
        } else {
            self.nodes[ret].token = from.token;
        }
        ret
    }

    /// Fills the table at `table` with all the children in the sub-tree at the
    /// given depth. `level` is the current level in the table: at 0 the current
    /// node is stored, whether it is a leaf or not.
    fn node_fill(
        &mut self,
        table: usize,
        binodes: &mut [BiNode],
        binode: usize,
        level: i32,
        depth: i32,
    ) {
        if level <= 0 || binodes[binode].nbits == 0 {
            binodes[binode].depth = (depth - level) as u8;
            let node = self.tree_collapse(binodes, binode) as u32;
            for i in 0..1usize << level {
                self.table[table + i] = node;
            }
        } else {
            let level = level - 1;
            let children = binodes[binode].nodes;
            self.node_fill(table, binodes, children[0], level, depth);
            self.node_fill(
                table + (1usize << level),
                binodes,
                children[1],
                level,
                depth,
            );
        }
    }

    /// Finds the largest complete sub-tree rooted at the current node and collapses
    /// it into a single node, then does the same with all the children of that
    /// node.
    fn tree_collapse(&mut self, binodes: &mut [BiNode], binode: usize) -> usize {
        let mindepth = tree_mindepth(binodes, binode);
        let mut depth = mindepth;
        let mut occupancy = 1 << mindepth;
        loop {
            let loccupancy = occupancy;
            depth += 1;
            occupancy = tree_occupancy(binodes, binode, depth);
            if !(occupancy > loccupancy && occupancy >= 1 << (depth - OC_HUFF_SLUSH).max(0)) {
                break;
            }
        }
        depth -= 1;
        if depth <= 1 {
            return self.tree_copy(binodes, binode);
        }
        let root = self.node_init(depth);
        self.nodes[root].depth = binodes[binode].depth;
        let table = self.nodes[root].nodes as usize;
        self.node_fill(table, binodes, binode, depth, depth);
        root
    }

    /// `oc_huff_token_decode`: unpacks a single token using this tree.
    #[inline]
    pub(crate) fn token_decode(&self, opb: &mut PackBuf) -> usize {
        let mut node = self.nodes[0];
        while node.nbits != 0 {
            let bits = opb.look(i32::from(node.nbits));
            node = self.nodes[self.table[node.nodes as usize + bits] as usize];
            opb.adv(i32::from(node.depth));
        }
        usize::from(node.token)
    }
}

/// `oc_huff_trees_unpack`: unpacks a set of Huffman trees, and reduces them to
/// a collapsed representation.
pub(crate) fn huff_trees_unpack(opb: &mut PackBuf) -> Result<Vec<HuffTree>, i32> {
    let mut trees = Vec::with_capacity(TH_NHUFFMAN_TABLES);
    for _ in 0..TH_NHUFFMAN_TABLES {
        // Unpack the full tree into a temporary buffer.
        let mut binodes = [BiNode::default(); 511];
        let ret = tree_unpack(opb, &mut binodes, 0, 511);
        if ret < 0 {
            return Err(ret);
        }
        // And collapse it.
        let mut tree = HuffTree {
            nodes: Vec::new(),
            table: Vec::new(),
        };
        tree.tree_collapse(&mut binodes, 0);
        trees.push(tree);
    }
    Ok(trees)
}
