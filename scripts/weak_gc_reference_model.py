"""Standalone, dependency-free reachability oracle for acro-ecma's future weak GC.

This is NOT the engine collector. Run ``python3 scripts/weak_gc_reference_model.py``.
It models object targets only; symbol liveness and host cleanup scheduling need
separate engine/host verification. The graph is immutable across a collection.
"""

from dataclasses import dataclass, field
import unittest


@dataclass(frozen=True)
class RegistryCell:
    target: int
    held: int
    token: int | None = None


@dataclass
class Graph:
    # Each ID identifies an object, never a reused arena index within a cycle.
    strong: dict[int, tuple[int, ...]] = field(default_factory=dict)
    weak_refs: dict[int, int] = field(default_factory=dict)
    registries: dict[int, tuple[int, tuple[RegistryCell, ...]]] = field(
        default_factory=dict
    )  # registry ID -> (callback, cells)
    weak_maps: dict[int, tuple[tuple[int, int], ...]] = field(default_factory=dict)
    weak_sets: dict[int, tuple[int, ...]] = field(default_factory=dict)

    def collect(self, roots: set[int], kept_alive: set[int] | None = None):
        """Compute exact object liveness, weak clearing and deterministic forwarding.

        A live WeakMap's value is traced iff its key is live. Pending entries
        are indexed by key *only for this collection*; a newly live key wakes
        its waiters once. The algorithm examines every reachable ephemeron once
        and activates it at most once (linear expected work and scratch).

        The returned snapshot is a proposal: no input containers are mutated.
        The production GC must additionally make OOM in scratch planning atomic.
        """
        known = set(self.strong) | set(self.weak_refs) | set(self.registries)
        known |= set(self.weak_maps) | set(self.weak_sets)
        for targets in self.strong.values():
            known.update(targets)
        for callback, cells in self.registries.values():
            known.add(callback)
            for cell in cells:
                known.update((cell.target, cell.held))
                if cell.token is not None:
                    known.add(cell.token)
        for pairs in self.weak_maps.values():
            for key, value in pairs:
                known.update((key, value))
        for keys in self.weak_sets.values():
            known.update(keys)
        known.update(self.weak_refs.values())

        live: set[int] = set()
        pending: list[int] = []
        waiting: dict[int, list[int]] = {}
        inspected = 0
        activated = 0

        def mark(value: int):
            if value not in live:
                live.add(value)
                pending.append(value)

        for value in roots | (kept_alive or set()):
            mark(value)
        while pending:
            owner = pending.pop()
            # If a key becomes live after its map was scanned, wake only that
            # key's pending values. No global ephemeron-rescan fixpoint.
            for value in waiting.pop(owner, ()):
                activated += 1
                mark(value)
            for value in self.strong.get(owner, ()):
                mark(value)
            if owner in self.registries:
                callback, cells = self.registries[owner]
                mark(callback)
                for cell in cells:
                    mark(cell.held)
            for key, value in self.weak_maps.get(owner, ()):
                inspected += 1
                if key in live:
                    activated += 1
                    mark(value)
                else:
                    waiting.setdefault(key, []).append(value)

        # Dense forwarding order is intentionally different from old handles.
        forwarded = {old: new for new, old in enumerate(sorted(live))}
        weak_refs = {
            forwarded[owner]: forwarded.get(target)
            for owner, target in self.weak_refs.items()
            if owner in live
        }
        weak_maps = {
            forwarded[owner]: tuple(
                (forwarded[key], forwarded[value])
                for key, value in pairs
                if key in live
            )
            for owner, pairs in self.weak_maps.items()
            if owner in live
        }
        weak_sets = {
            forwarded[owner]: tuple(forwarded[key] for key in keys if key in live)
            for owner, keys in self.weak_sets.items()
            if owner in live
        }
        registries = {}
        cleanup = []
        for owner, (callback, cells) in self.registries.items():
            if owner not in live:
                continue
            registered = []
            for cell in cells:
                if cell.target not in live:
                    # The registry owns the held value until a separate task
                    # consumes it. Never invoke a callback during collection.
                    cleanup.append((forwarded[owner], forwarded[cell.held]))
                else:
                    registered.append(
                        (forwarded[cell.target], forwarded[cell.held],
                         forwarded.get(cell.token))
                    )
            registries[forwarded[owner]] = (forwarded[callback], tuple(registered))
        return {
            "live": live,
            "forwarded": forwarded,
            "weak_refs": weak_refs,
            "registries": registries,
            "cleanup": tuple(cleanup),
            "weak_maps": weak_maps,
            "weak_sets": weak_sets,
            "ephemeron_scans": inspected,
            "ephemeron_activations": activated,
            "ephemeron_waiters": sum(map(len, waiting.values())),
            "known_nodes": len(known),
        }


class WeakGcOracleTests(unittest.TestCase):
    def test_weakref_shared_dead_target_and_forwarding(self):
        graph = Graph(strong={1: (3,)}, weak_refs={3: 98, 5: 98})
        result = graph.collect({1, 5})
        self.assertNotIn(98, result["live"])
        self.assertIsNone(result["weak_refs"][result["forwarded"][3]])
        self.assertIsNone(result["weak_refs"][result["forwarded"][5]])

    def test_kept_alive_until_checkpoint(self):
        graph = Graph(weak_refs={1: 98})
        while_kept = graph.collect({1}, {98})
        self.assertEqual(
            while_kept["weak_refs"][while_kept["forwarded"][1]],
            while_kept["forwarded"][98],
        )
        after_checkpoint = graph.collect({1}, set())
        self.assertIsNone(after_checkpoint["weak_refs"][0])

    def test_registry_held_strong_target_and_token_weak(self):
        graph = Graph(registries={1: (2, (RegistryCell(3, 4, 5),))})
        result = graph.collect({1})
        self.assertEqual(result["live"], {1, 2, 4})
        self.assertEqual(result["cleanup"], ((0, 2),))
        self.assertEqual(result["registries"][0], (1, ()))
        self.assertEqual(graph.registries[1][1][0].target, 3)

    def test_registry_token_weak_when_target_survives(self):
        graph = Graph(registries={1: (2, (RegistryCell(3, 4, 5),))})
        result = graph.collect({1, 3})
        self.assertNotIn(5, result["live"])
        self.assertEqual(result["registries"][0][1], ((2, 3, None),))
        self.assertEqual(result["cleanup"], ())

    def test_held_value_indirectly_keeps_target_alive(self):
        # Although held === target is invalid in JS, held -> target is valid.
        # This normal strong edge prevents finalization; it must not be skipped.
        graph = Graph(
            strong={4: (3,)},
            registries={1: (2, (RegistryCell(3, 4),))},
        )
        result = graph.collect({1})
        self.assertEqual(result["live"], {1, 2, 3, 4})
        self.assertEqual(result["cleanup"], ())

    def test_surviving_weakref_forwards_without_index_aliasing(self):
        graph = Graph(weak_refs={3: 99})
        live = graph.collect({3, 99})
        self.assertEqual(live["forwarded"], {3: 0, 99: 1})
        self.assertEqual(live["weak_refs"], {0: 1})
        dead = graph.collect({3})
        self.assertEqual(dead["weak_refs"], {0: None})
        self.assertNotIn(99, dead["forwarded"])

    def test_registry_unreachable_does_not_own_held_value(self):
        graph = Graph(registries={1: (2, (RegistryCell(3, 4, 5),))})
        result = graph.collect(set())
        self.assertEqual(result["live"], set())
        self.assertEqual(result["cleanup"], ())

    def test_ephemeron_back_reference_cycle_dies(self):
        # 2 -> 3: a value may refer to its own key without keeping it alive.
        graph = Graph(strong={3: (2,)}, weak_maps={1: ((2, 3),)})
        result = graph.collect({1})
        self.assertEqual(result["live"], {1})
        self.assertEqual(result["weak_maps"], {0: ()})

    def test_late_key_activation_and_transitive_ephemerons(self):
        # Map 1 is scanned before key 2 becomes live through strong path 8 -> 2;
        # value 3 then makes the next key 4 live, activating value 5.
        graph = Graph(strong={8: (2,), 3: (4,)}, weak_maps={1: ((2, 3), (4, 5))})
        result = graph.collect({1, 8})
        self.assertEqual(result["live"], {1, 2, 3, 4, 5, 8})
        self.assertEqual(result["ephemeron_scans"], 2)
        self.assertEqual(result["ephemeron_activations"], 2)

    def test_weakset_does_not_keep_member_alive(self):
        graph = Graph(weak_sets={1: (2, 3)})
        result = graph.collect({1, 3})
        self.assertEqual(result["weak_sets"], {0: (1,)})

    def test_work_is_linear_in_reachable_ephemerons(self):
        n = 10_000
        graph = Graph(weak_maps={1: tuple((2 + i, n + 2 + i) for i in range(n))})
        result = graph.collect({1})
        self.assertEqual(result["ephemeron_scans"], n)
        self.assertEqual(result["ephemeron_activations"], 0)
        self.assertEqual(result["ephemeron_waiters"], n)
        self.assertEqual(result["live"], {1})


if __name__ == "__main__":
    unittest.main()
