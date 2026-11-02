# Trusted-fixture script focus evidence

## Scope

Trusted-fixture elements expose zero-argument `focus()` and `blur()` methods. A focusable connected worker node becomes the immediate worker-local target; the same task observes it through `document.activeElement` and the exact `:focus` selector. A later blur clears the target only when its receiver is current. The methods add no focus event dispatch or JavaScript focus options.

Each completed task checkpoint can publish at most one coalesced focus request through the worker's bounded result queue. A request carries the script document generation, sequence, target, prior target and owner focus revision. The UI owner validates the target against its current rendered document, updates the existing link or keyboard controller and focus styles, then returns one bounded acknowledgement. This handshake is enabled for update-wakeup workers whose owners drain results with `take_updates`; snapshot-only and no-wakeup workers restore the owner focus state at checkpoint completion. The update-wakeup worker parks before running another queued task until it applies the matching acknowledgement or sees a newer native owner revision. Requests with stale owner revisions and targets the fixture cannot render or focus are rejected; the worker then uses the owner-resolved state. Shutdown, owner revision changes, acknowledgements, and result-queue draining wake their corresponding parked worker paths.

This is an Acrolium trusted-fixture interaction slice, not general HTML focus conformance. The bounded `FocusEvent` constructor subset is documented separately; these focus methods do not dispatch trusted focus events. Focus options, scrolling, transient user-activation policy, shadow focus, editing hosts, image-map areas, assistive-technology integration and external-page JavaScript remain unsupported. The current HTML Standard includes focus allowance and option behavior beyond this fixture subset: [HTML Standard focus methods](https://html.spec.whatwg.org/multipage/interaction.html#dom-focus).

## Deterministic coverage

- `element_focus_and_blur_update_worker_state_synchronously` checks method availability and function length, same-task active-element and selector updates, blur behavior, request coalescing and sequencing, default-type text inputs, negative `tabindex`, unfocusable/disabled no-ops, matching acknowledgements and stale-owner supersession.
- `worker_publishes_script_focus_and_applies_owner_ack_before_the_next_task` verifies a focus-only worker result wakes the owner without a dispatch-result ID, duplicate acknowledgements are rejected, and the next task observes the owner-acknowledged target.
- `newer_owner_focus_revision_unparks_and_supersedes_script_focus` verifies an old acknowledgement cannot overwrite a newer native focus target. `script_focus_requests_use_rendered_owner_validation_and_native_revisions` checks rendered-target acceptance and restyling, default-type input support, hidden-target rejection, native focus-visible revision changes, stale request rejection and script blur.

## Resource and verification limits

The worker transports focus requests through the existing fixed-capacity result channel and stores only one acknowledgement slot. Owner focus values use a seqlock-style atomic snapshot; there is no per-task focus vector or unbounded request queue. A request parks the worker until it is resolved, so UI event-loop delivery and teardown wake behavior are part of the contract. No allocation benchmark, native GUI run, physical keyboard test, accessibility validation or cross-browser focus comparison is claimed.
