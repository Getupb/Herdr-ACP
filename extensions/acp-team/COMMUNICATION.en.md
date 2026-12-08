# Communication settings (preview)

Open **Menu → Settings → Communication** in the native terminal. **Enter** saves and **Esc** closes.

- **Block**: stop a selected ACP agent, including the active lead, from sending or receiving tasks and notes through Herdr. It does not remove the CLI, prevent direct operator prompts, or intercept activity outside the Herdr bridge.
- **Failover**: set an ordered list of alternates for a member. Herdr won't replay work when it cannot tell whether a previous attempt made changes.
- **Memory**: save each ACP agent’s role and context, including the active lead’s. Only that ACP agent receives its own identity and memory. Do not store credentials in these fields.
- **Rules**: write collaboration instructions, such as asking agents to cite evidence. Rules don't supersede blocking or permissions.

The right sidebar keeps **Outputs** above **Communication status**. The lower section reports dispatch, activity, results, blocked routes, handoffs, and accepted notes within the active workspace, without showing task text or opening worker terminals.