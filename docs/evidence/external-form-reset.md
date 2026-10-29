# Static HTTPS form reset evidence

## Supported slice

Enabled, visible, rendered external `button[type=reset]` and `input[type=reset]` controls join sequential Tab order and accept primary-pointer, Enter and Space activation. A supported explicit label forwards pointer activation to its reset input. The worker resolves the activated reset control's current form owner when applying the uncanceled click default. Reset restores supported text-state input and textarea values from their current defaults and checkbox/radio checkedness from current `checked` attributes.

The host checks that the retained document generation is current before exposing an external reset control to focus or activation. The worker rejects stale generation tasks. External scripts and inline event-handler attributes remain inert, so external pages cannot install reset listeners to cancel the reset event. Ordinary buttons are not added to external Tab order; direct submitter controls have a separate bounded GET path, while disabled controls/fieldsets and hidden controls remain ineligible. Constraint validation and general form APIs are unsupported.

## Deterministic coverage

`external_reset_controls_support_pointer_enter_and_space_without_scripts` verifies label forwarding, pointer button activation, Enter and Space, default restoration for text input, textarea, checkbox and radio controls, isolation between implicit and explicit form owners, button filtering and inert scripts. `stale_reset_button_task_does_not_dispatch_or_reset_controls` verifies that the worker discards a queued reset task after generation replacement without dispatching or changing form state. The exact source commit also has a current-generation host eligibility check.

The local workspace gate, formatting check, no-hosted-CI guard and render fixture smoke passed on the source commit. A subsequent native render smoke on the unchanged source also matched its nine visual baselines, zoomed overlay and block-scroll probe; it did not capture this external page or exercise its controls. These deterministic/model checks do not establish physical native keyboard or pointer delivery, external reset-event cancellation, full form behavior, HTML/CSS conformance or browser interoperability.
