export interface MessageBlock {
    role: string;
    kind: string;
    name?: string;
    callId?: string;
    content: string;
    timestamp?: string;
    seqStart: number;
    seqEnd: number;
    model?: string;
    isError?: boolean;
    truncated?: boolean;
}

export interface ToolRow {
    primary: MessageBlock;
    parts: MessageBlock[];
}

export function isToolCall(block: MessageBlock): boolean {
    return block.kind === 'function_call' || block.kind === 'tool_use';
}

export function isToolBlock(block: MessageBlock): boolean {
    return isToolCall(block) || block.kind === 'function_call_output' || block.kind === 'tool_result';
}

export function groupToolCallBlocks(blocks: MessageBlock[]): (MessageBlock | ToolRow[])[] {
    const grouped: (MessageBlock | ToolRow[])[] = [];
    const calls = new Map<string, ToolRow>();
    let rows: ToolRow[] | undefined;
    for (let index = 0; index < blocks.length; index++) {
        let block = blocks[index];
        if (block.kind !== 'thinking' && !isToolBlock(block)) {
            grouped.push(block);
            rows = undefined;
            calls.clear();
            continue;
        }
        if (!rows) {
            rows = [];
            grouped.push(rows);
        }

        const start = index;
        if (block.kind === 'thinking') {
            while (blocks[index + 1]?.kind === 'thinking') index++;
            const next = blocks[index + 1];
            if (next && isToolCall(next)) block = blocks[++index];
        } else if (!isToolCall(block)) {
            // Parallel calls can finish out of order. Without IDs only pair adjacent matches.
            const previous = rows[rows.length - 1];
            let match = block.callId ? calls.get(block.callId) : undefined;
            if (!block.callId && previous && previous.primary === blocks[index - 1]
                && isToolCall(previous.primary) && !previous.primary.callId
                && (!block.name || block.name === previous.primary.name)) {
                match = previous;
            }
            if (match) {
                match.parts.push(block);
                continue;
            }
        }
        const row = { primary: block, parts: blocks.slice(start, index + 1) };
        rows.push(row);
        if (block.callId && isToolCall(block)) calls.set(block.callId, row);
    }
    return grouped;
}

export type ToolAction = 'read' | 'run' | 'edit' | 'write' | 'search' | 'delegate' | 'tool' | 'thinking' | 'output';

export function toolAction(block: MessageBlock): ToolAction {
    if (block.kind === 'thinking') return 'thinking';
    if (!isToolCall(block)) return 'output';
    switch (block.name?.toLowerCase()) {
        case 'read': case 'read_file': return 'read';
        case 'bash': case 'shell': case 'shell_command': case 'exec': case 'exec_command': case 'terminal': return 'run';
        case 'edit': case 'multiedit': case 'edit_file': case 'apply_patch': return 'edit';
        case 'write': case 'write_file': return 'write';
        case 'glob': case 'grep': case 'search': case 'web_search': case 'websearch': return 'search';
        case 'task': case 'agent': case 'spawn_agent': case 'subagent': return 'delegate';
        default: return 'tool';
    }
}

export function summarizeTools(rows: ToolRow[]) {
    const actions: ToolAction[] = [];
    let count = 0;
    for (const { primary } of rows) {
        if (!isToolCall(primary)) continue;
        count++;
        if (actions.length < 3) {
            const action = toolAction(primary);
            if (!actions.includes(action)) actions.push(action);
        }
    }
    return { actions, count, remaining: count - actions.length };
}
