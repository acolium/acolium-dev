# Core data model

The initial engine uses compact integer identities and contiguous arenas rather than `Rc<RefCell<_>>` object graphs.

## Node identity

`NodeId` is encoded as `NonZeroU32(index + 1)`. The encoding means `Option<NodeId>` occupies four bytes too, which matters because each DOM node has several optional structural links. Exhausting the representable range is an explicit allocation failure rather than silently widening identities on 64-bit hosts.

Benefits:
- child/parent links are fixed-width IDs instead of heap pointers and reference counts;
- node storage has good traversal locality;
- ownership is document-scoped and explicit;
- later generations or arena compaction can be introduced behind APIs without infecting renderer layers.

## Geometry

Geometry is expressed in `f32` CSS pixels. Device-pixel conversion belongs at the platform/GPU boundary so layout does not depend on monitor scale.
