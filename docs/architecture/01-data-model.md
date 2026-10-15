# Core data model

The initial engine uses compact integer identities and contiguous arenas rather than `Rc<RefCell<_>>` object graphs.

## Why
- child/parent links cost fixed-width IDs instead of multiple heap pointers and reference counts;
- node storage has good traversal locality;
- ownership is document-scoped and explicit;
- later generational IDs or arena compaction can be introduced behind APIs without infecting renderer layers.

`NodeId` is 32-bit. Exhausting that space is treated as an allocation failure rather than widening every node link on 64-bit hosts.

Geometry is expressed in `f32` CSS pixels. Device-pixel conversion belongs at the platform/GPU boundary so layout does not depend on monitor scale.
