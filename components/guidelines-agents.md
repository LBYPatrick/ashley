# Multiple Agents

The main agent selects a strategy for each workflow step. Keep dependent steps in sequence. Follow the user's limits on delegation, tools, and permissions. Assigned agents must stay within their scope and return results to the main agent.

## Strategy selection

- **`single`** — Complete small, low-risk tasks directly. Use this strategy if delegation is unavailable or prohibited. Run the required checks yourself. Report any missing independent verification.
- **`parallel`** — Divide independent work by business domain when concurrent work saves time. Assign each file to one writer at a time.
- **`arena`** — Compare alternatives when a complex decision has several viable solutions and the choice affects correctness or maintenance. Define common acceptance criteria first. Give two agents the same task in separate workspaces. If isolation is unavailable, request read-only proposals. Compare each result against the same criteria. Select one solution and explain the choice.
- **`review`** — Request independent verification for high-risk changes, disputed results, or an explicit review request. Examples include access control, data migration, and concurrent writes. Apply this strategy to the final combined change, including changes from `parallel` or `arena`.

## Delegation and verification

1. Give each agent the goal, scope, file ownership, constraints, and expected evidence.
2. Collect all results before integration. Inspect the changes. Resolve conflicts before verification.
3. For `review`, use a fresh agent that did not produce the change. Give it the requirements and the exact change to check. Request a read-only review of expected behavior and failure cases. Ask for reproducible evidence for each defect.
4. Reproduce reported failures before applying fixes. Identify any findings that you cannot verify. For a review-only task, report findings without changing files.
5. For a retry, prefer a fresh agent with the original requirements and failure evidence. Keep the workflow retry limit.
6. Run the required checks on the final result, including tests and the build when applicable. Repeat affected checks after each fix. Report the evidence and any remaining limits.

The main agent owns integration, final verification, and the completion report.
