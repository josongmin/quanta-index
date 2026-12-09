use super::{IndexError, MemoryLease, MemoryLifetime, ObjectRef, WorkBudget, WorkUsage};

#[derive(Clone, Copy)]
enum Node<V> {
    Leaf { reference: ObjectRef, value: V },
    Branch { bit: u8, children: [usize; 2] },
}

/// A request-local crit-bit tree for exact immutable object addresses.
///
/// Branch bits strictly increase along a path, limiting a traversal to 256
/// branch visits. Work is charged for each node access and write, including
/// copies during growth. Each address adds one leaf and, after the first
/// address, one branch to the admitted arena.
pub struct ObjectRefTrie<V> {
    nodes: Vec<Node<V>>,
    root: Option<usize>,
    memory: Option<MemoryLease>,
}

impl<V> Default for ObjectRefTrie<V> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            root: None,
            memory: None,
        }
    }
}

impl<V: Copy> ObjectRefTrie<V> {
    pub fn get(
        &self,
        reference: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<Option<&V>, IndexError> {
        Ok(self
            .seek_leaf(reference, budget)?
            .filter(|&(_, found, _)| found == reference)
            .map(|(_, _, value)| value))
    }

    pub fn get_mut(
        &mut self,
        reference: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<Option<&mut V>, IndexError> {
        let Some((index, _, _)) = self
            .seek_leaf(reference, budget)?
            .filter(|&(_, found, _)| found == reference)
        else {
            return Ok(None);
        };
        Self::charge_nodes(1, budget)?;
        match self.nodes.get_mut(index) {
            Some(Node::Leaf { value, .. }) => Ok(Some(value)),
            Some(Node::Branch { .. }) | None => Err(IndexError::DigestConflict),
        }
    }

    /// Preserve the first value for an address and return it on a duplicate.
    pub fn insert_if_absent(
        &mut self,
        reference: ObjectRef,
        value: V,
        budget: &mut WorkBudget,
    ) -> Result<Option<V>, IndexError> {
        let Some((_, found, existing)) = self.seek_leaf(reference, budget)? else {
            self.reserve_insert(1, false, budget)?;
            self.root = Some(self.nodes.len());
            self.nodes.push(Node::Leaf { reference, value });
            return Ok(None);
        };
        let Some(bit) = different_bit(reference, found)? else {
            return Ok(Some(*existing));
        };

        // Splice immediately above the first subtree that skips this bit.
        let mut subtree = self.root.ok_or(IndexError::DigestConflict)?;
        let mut parent = None;
        while let Node::Branch {
            bit: current,
            children,
        } = self.inspect(subtree, budget)?
        {
            if *current == bit {
                return Err(IndexError::DigestConflict);
            }
            if *current > bit {
                break;
            }
            let side = branch_side(reference, *current)?;
            parent = Some((subtree, side));
            subtree = *children.get(side).ok_or(IndexError::DigestConflict)?;
        }
        let leaf = self.nodes.len();
        let branch = leaf.checked_add(1).ok_or(IndexError::ResourceLimited)?;
        let children = if branch_side(reference, bit)? == 0 {
            [leaf, subtree]
        } else {
            [subtree, leaf]
        };
        self.reserve_insert(2, parent.is_some(), budget)?;
        if let Some((parent, side)) = parent {
            let Some(Node::Branch { children, .. }) = self.nodes.get_mut(parent) else {
                return Err(IndexError::DigestConflict);
            };
            *children.get_mut(side).ok_or(IndexError::DigestConflict)? = branch;
        } else {
            self.root = Some(branch);
        }
        self.nodes.push(Node::Leaf { reference, value });
        self.nodes.push(Node::Branch { bit, children });
        Ok(None)
    }

    fn seek_leaf(
        &self,
        reference: ObjectRef,
        budget: &mut WorkBudget,
    ) -> Result<Option<(usize, ObjectRef, &V)>, IndexError> {
        budget.checkpoint()?;
        let Some(mut index) = self.root else {
            return Ok(None);
        };
        loop {
            match self.inspect(index, budget)? {
                Node::Leaf { reference, value } => return Ok(Some((index, *reference, value))),
                Node::Branch { bit, children } => {
                    let side = branch_side(reference, *bit)?;
                    index = *children.get(side).ok_or(IndexError::DigestConflict)?;
                }
            }
        }
    }

    fn inspect(&self, index: usize, budget: &mut WorkBudget) -> Result<&Node<V>, IndexError> {
        Self::charge_nodes(1, budget)?;
        self.nodes.get(index).ok_or(IndexError::DigestConflict)
    }

    fn reserve_insert(
        &mut self,
        additions: usize,
        replace_parent: bool,
        budget: &mut WorkBudget,
    ) -> Result<(), IndexError> {
        let needed = self
            .nodes
            .len()
            .checked_add(additions)
            .ok_or(IndexError::ResourceLimited)?;
        let writes = additions
            .checked_add(usize::from(replace_parent))
            .ok_or(IndexError::ResourceLimited)?;
        if needed <= self.nodes.capacity() {
            return Self::charge_nodes(writes, budget);
        }
        let capacity = self.nodes.capacity().saturating_mul(2).max(needed);
        let bytes = Self::node_bytes(capacity)?;
        let memory = budget.reserve_memory(bytes, MemoryLifetime::Temporary)?;
        let touched = self
            .nodes
            .len()
            .checked_add(writes)
            .ok_or(IndexError::ResourceLimited)?;
        Self::charge_nodes(touched, budget)?;
        let mut nodes = Vec::new();
        nodes
            .try_reserve_exact(capacity)
            .map_err(|_error| IndexError::ResourceLimited)?;
        if nodes.capacity() > capacity {
            return Err(IndexError::ResourceLimited);
        }
        nodes.extend_from_slice(&self.nodes);
        self.nodes = nodes;
        drop(std::mem::replace(&mut self.memory, memory));
        Ok(())
    }

    fn node_bytes(count: usize) -> Result<u64, IndexError> {
        let bytes = count
            .checked_mul(std::mem::size_of::<Node<V>>())
            .ok_or(IndexError::ResourceLimited)?;
        u64::try_from(bytes).map_err(|_error| IndexError::ResourceLimited)
    }

    fn charge_nodes(count: usize, budget: &mut WorkBudget) -> Result<(), IndexError> {
        budget.charge(WorkUsage {
            bytes: Self::node_bytes(count)?,
            ..WorkUsage::default()
        })
    }
}

fn different_bit(left: ObjectRef, right: ObjectRef) -> Result<Option<u8>, IndexError> {
    let differing = left
        .0
        .0
        .into_iter()
        .zip(right.0.0)
        .enumerate()
        .find_map(|(byte, (left, right))| (left != right).then_some((byte, left ^ right)));
    let Some((byte, xor)) = differing else {
        return Ok(None);
    };
    // A digest has 32 bytes, so the byte and in-byte bit fit in eight bits.
    let byte = u8::try_from(byte).map_err(|_error| IndexError::DigestConflict)?;
    let bit = u8::try_from(xor.leading_zeros()).map_err(|_error| IndexError::DigestConflict)?;
    Ok(Some((byte << 3) | bit))
}

fn branch_side(reference: ObjectRef, bit: u8) -> Result<usize, IndexError> {
    let byte = reference
        .0
        .0
        .get(usize::from(bit >> 3))
        .ok_or(IndexError::DigestConflict)?;
    Ok(usize::from((byte & (0x80 >> (bit & 7))) != 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RequestBudgetV1;
    use crate::index::{Digest, MemoryScope, MemoryScopePort, WorkLimits};
    use std::{sync::Arc, time::Duration};

    fn budget(bytes: u64) -> WorkBudget {
        WorkBudget::with_request(
            WorkLimits {
                reads: 0,
                writes: 0,
                bytes,
                mutations: 0,
            },
            RequestBudgetV1::for_duration(Duration::from_secs(30)),
        )
    }

    fn require(condition: bool, message: &'static str) -> Result<(), IndexError> {
        if condition {
            Ok(())
        } else {
            Err(IndexError::BackendViolation(message.into()))
        }
    }

    fn singleton(bit: u8) -> Result<ObjectRef, IndexError> {
        let mut bytes = [0; 32];
        *bytes
            .get_mut(usize::from(bit >> 3))
            .ok_or(IndexError::DigestConflict)? = 0x80 >> (bit & 7);
        Ok(ObjectRef(Digest(bytes)))
    }

    #[test]
    fn addresses_can_share_any_prefix_with_bounded_lookup_work() -> Result<(), IndexError> {
        let base = ObjectRef(Digest([0; 32]));
        let mut trie = ObjectRefTrie::<u16>::default();
        let mut build = budget(16 * 1024 * 1024);
        require(
            trie.insert_if_absent(base, 256, &mut build)?.is_none(),
            "initial leaf expected",
        )?;
        for bit in 0_u8..=u8::MAX {
            require(
                trie.insert_if_absent(singleton(bit)?, u16::from(bit), &mut build)?
                    .is_none(),
                "distinct address replaced a leaf",
            )?;
        }
        let traversal = ObjectRefTrie::<u16>::node_bytes(257)?;
        let mut lookup = budget(traversal);
        require(
            trie.get(base, &mut lookup)? == Some(&256),
            "base leaf missing",
        )?;
        require(
            lookup.usage().bytes == traversal && lookup.usage().reads == 0,
            "the maximum-depth path must charge exactly 256 branches and one leaf",
        )?;
        for bit in 0_u8..=u8::MAX {
            let mut lookup = budget(traversal);
            require(
                trie.get(singleton(bit)?, &mut lookup)? == Some(&u16::from(bit)),
                "incorrect leaf for single-bit address",
            )?;
        }
        require(
            trie.get(ObjectRef(Digest([255; 32])), &mut budget(traversal))?
                .is_none(),
            "a matching branch path is not an exact key match",
        )
    }

    struct RefuseMemory;

    impl MemoryScopePort for RefuseMemory {
        fn reserve(
            &self,
            _bytes: u64,
            _lifetime: MemoryLifetime,
        ) -> Result<MemoryLease, IndexError> {
            Err(IndexError::ResourceLimited)
        }
    }

    #[test]
    fn refused_splice_keeps_the_existing_leaf() -> Result<(), IndexError> {
        let first = singleton(0)?;
        let other = singleton(255)?;
        let mut trie = ObjectRefTrie::<u8>::default();
        let mut build = budget(1024);
        require(
            trie.insert_if_absent(first, 7, &mut build)?.is_none(),
            "initial leaf expected",
        )?;

        let inspections = ObjectRefTrie::<u8>::node_bytes(2)?;
        let mut refused_work = budget(inspections);
        require(
            trie.insert_if_absent(other, 8, &mut refused_work) == Err(IndexError::ResourceLimited),
            "growth must be billed before replacing the parent link",
        )?;
        require(
            refused_work.usage().bytes == inspections,
            "existing leaf inspected twice",
        )?;
        let mut refused_memory = budget(1024);
        refused_memory.bind_memory_scope(Some(MemoryScope::new(Arc::new(RefuseMemory))));
        require(
            trie.insert_if_absent(other, 8, &mut refused_memory)
                == Err(IndexError::ResourceLimited),
            "growth needs a memory grant",
        )?;
        require(trie.nodes.len() == 1, "refused splice modified arena")?;
        require(
            trie.get(first, &mut build)? == Some(&7),
            "existing leaf erased",
        )?;
        require(
            trie.get(other, &mut build)?.is_none(),
            "refused leaf appeared",
        )?;
        require(
            trie.insert_if_absent(other, 8, &mut build)?.is_none(),
            "retry failed",
        )?;
        require(
            trie.insert_if_absent(other, 9, &mut build)? == Some(8)
                && trie.get(other, &mut build)? == Some(&8),
            "duplicate must preserve its original value",
        )
    }
}
