# Path of Building 2

<!-- impeccable:product-schema 1 -->

## Platform

Native Windows and Linux desktop. A future browser frontend should be able to reuse the Rust core.

## Users and purpose

Existing Path of Exile 2 players plan and compare builds offline. They need to see how an edit affects the character without losing their place in the tree or their saved work.

## Constraints

Keep the familiar build bar, tab names, stat sidebar, tree artwork and game terminology. Use Rust at runtime. Separate presentation and platform services from build state and calculations. Distinguish partial results from complete ones. Evaluate the port against the existing planner and track upstream changes between major game patches.
