# CSS declaration importance evidence

The supported author declaration subset recognizes a terminal `!important` annotation, ASCII-case-insensitively, with supported CSS whitespace before the delimiter and between the delimiter and the `important` keyword. Invalid declaration values remain ignored before cascade ordering.

The author cascade sorts supported declarations by importance, inline style status, selector specificity, stylesheet source order and declaration order. This lets stylesheet-important values beat normal inline values and inline-important values beat stylesheet-important values. Normal inline declarations retain precedence over normal stylesheet declarations. User-agent/user origins, cascade layers, animations, transitions and the broader CSS tokenizer remain outside this contract.

`acro-style` unit tests cover parsing, shorthand expansion, and the priority/specificity/order cases. A 128-rule by 1,024-element selective stylesheet verifies that indexed and scanning resolvers produce identical complete style trees with important declarations. The source-level implementation reuses the style pass's candidate vector and performs one candidate sort per element; selector matching remains a single pass. No allocator, RSS or performance benchmark is claimed.
