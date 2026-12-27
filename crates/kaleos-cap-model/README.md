# kaleos-cap-model

A small, readable model of how KaleOS handles capabilities, in Rust without `std`, allocation or `unsafe`.

- **Handles** carry a slot index and a generation, so a handle to a revoked slot stays invalid after the slot is reused.
- **Derivation** can only remove rights. A child never holds a right its parent lacks.
- **Revocation** removes a capability and everything derived from it, without recursion.
- **Tokens** bind a handle to a task and a resource type with a SipHash-2-4 tag, compared in constant time at source level.

## Example

[`examples/revoke.rs`](examples/revoke.rs) hands a driver a weaker capability and takes it back:

```text
$ cargo run -p kaleos-cap-model --example revoke
live capabilities: 3
helper asks for write access: Err(RightsEscalation)
driver presents its token: true
helper presents the same token: false
revoked 2, helper still alive: false
slot 1 reused: old handle false, new handle true
```

## Checks

36 tests and 6 [Kani](https://github.com/model-checking/kani) harnesses run in CI on every push. The harnesses use tables of up to six slots.

## Limits

- This is a model for reading and checking the design. The kernel has its own implementation, which is not public.
- SipHash-2-4 is a keyed hash for short inputs. The token scheme has had no outside cryptographic review.
- The compiler's output has not been checked for constant-time behaviour.

Licensed under Apache-2.0 or MIT, at your option.
