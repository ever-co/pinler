// SPDX-License-Identifier: Apache-2.0
// What a person can decide about an action, in the order it is offered.
import type { NativeChoice } from '@ever-pinler/kit-ui';
import type { Action } from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';

const statuses = ['open', 'in_progress', 'implemented', 'verified', 'dismissed'] as const satisfies readonly Action['status'][];
const priorities = ['high', 'medium', 'low'] as const satisfies readonly Action['priority'][];

export const isStatus = (value: string): value is Action['status'] => (statuses as readonly string[]).includes(value);
export const isPriority = (value: string): value is Action['priority'] => (priorities as readonly string[]).includes(value);

export const statusChoices = (): NativeChoice[] => statuses.map((status) => ({ value: status, label: text(`action.${status}`) }));
export const priorityChoices = (): NativeChoice[] => priorities.map((priority) => ({ value: priority, label: text(`urgency.${priority}`) }));
