// SPDX-License-Identifier: Apache-2.0
// Made from packages/runtime/api-client/src/platform/document.json. Change the document, then run "pnpm --filter @ever-pinler/runtime-api-generator generate".
export interface paths {
    "/v1/platform/modules": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Lists the modules of this installation, with what the workspace switched. */
        get: operations["listModules"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/platform/modules/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Switches a module on or off for the workspace. */
        patch: operations["switchModule"];
        trace?: never;
    };
    "/v1/platform/plugins": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        /** Lists the plugins of this installation, with what the workspace set. */
        get: operations["listPlugins"];
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/platform/plugins/{id}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        /** Switches a plugin on or off for the workspace. */
        patch: operations["switchPlugin"];
        trace?: never;
    };
    "/v1/platform/plugins/{id}/account": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Removes the account of the workspace. */
        delete: operations["removePluginAccount"];
        options?: never;
        head?: never;
        /** Saves fields of the account a plugin works with. */
        patch: operations["savePluginAccount"];
        trace?: never;
    };
    "/v1/platform/plugins/{id}/accounts": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        /** Adds an account of a plugin beside the first one. */
        post: operations["addPluginAccount"];
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
    "/v1/platform/plugins/{id}/accounts/{accountId}": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        put?: never;
        post?: never;
        /** Removes an account beside the first one. */
        delete: operations["removePluginMoreAccount"];
        options?: never;
        head?: never;
        /** Saves the label and fields of an account beside the first one. */
        patch: operations["savePluginMoreAccount"];
        trace?: never;
    };
    "/v1/platform/plugins/{id}/settings": {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        get?: never;
        /** Replaces the settings of a plugin. */
        put: operations["savePluginSettings"];
        post?: never;
        delete?: never;
        options?: never;
        head?: never;
        patch?: never;
        trace?: never;
    };
}
export type webhooks = Record<string, never>;
export interface components {
    schemas: {
        /** @description The account a workspace saved, without its secrets. */
        Account: {
            /** @description The fields that have a value. */
            filled: string[];
            /** Format: date-time */
            savedAt: string;
            /** @description The values that are no secret. */
            shown: {
                [key: string]: string;
            };
        };
        /** @description One credential of an account, from a manifest. */
        AccountField: {
            label: string;
            name: string;
            /** @description Whether an account is incomplete without it. */
            required: boolean;
            /** @description A secret is never sent back. */
            secret: boolean;
        };
        /** @description The credentials a workspace can save. */
        AccountForm: {
            /** @description Sets of fields that are each enough beside the required ones. */
            anyOf: string[][];
            fields: components["schemas"]["AccountField"][];
        };
        /** @description One choice of a select. */
        Choice: {
            label: string;
            value: string;
        };
        /** @description One field of a form, from a manifest. */
        FormField: {
            /** @description For a select. A list the host keeps is filled in by the server. */
            choices?: components["schemas"]["Choice"][];
            help?: string;
            label: string;
            maximum?: number;
            maxLength?: number;
            minimum?: number;
            name: string;
            placeholder?: string;
            /** @description Whether it must be filled in. */
            required: boolean;
            /** @enum {string} */
            type: "text" | "textarea" | "number" | "switch" | "select";
            /** @description Whether a number must be whole. */
            whole?: boolean;
        };
        /** @description Why a part stays on. */
        Lock: {
            /** @enum {string} */
            reason: "always_on" | "needed_by" | "chosen_by_operator";
            /** @description The sentence a person reads. */
            sentence: string;
        };
        /** @description A module as a workspace sees it. */
        Module: {
            id: string;
            lock: null | components["schemas"]["Lock"];
            /** @description Whether it is on for this workspace. */
            on: boolean;
            phase: components["schemas"]["Phase"];
            /** @description What it does, in a sentence. */
            summary: string;
            /** @description Its name for people. */
            title: string;
            version: string;
        };
        /** @description An account the workspace saved beside the first one, without its secrets. */
        MoreAccount: {
            account: components["schemas"]["Account"];
            /** @description The id a module names it by. */
            id: string;
            /** @description What a person recognises it by. */
            label: string;
        };
        /** @enum {string} */
        Phase: "preview" | "stable" | "retiring";
        /** @description A plugin as a workspace sees it. */
        Plugin: {
            account: null | components["schemas"]["Account"];
            accountForm: null | components["schemas"]["AccountForm"];
            check: null | components["schemas"]["SettingsCheck"];
            /** @description Whether it has everything it needs. */
            configured: boolean;
            /** @description Whether it only pretends. */
            fake: boolean;
            id: string;
            lock: null | components["schemas"]["Lock"];
            /** @description The accounts the workspace saved beside the first one, in the order they were saved. */
            moreAccounts: components["schemas"]["MoreAccount"][];
            /** @description Whether it is on for this workspace. */
            on: boolean;
            phase: components["schemas"]["Phase"];
            /** @description The values, with the defaults where nothing was chosen. */
            settings: {
                [key: string]: string | number | boolean | null;
            };
            settingsForm: components["schemas"]["FormField"][];
            /** @description What it does, in a sentence. */
            summary: string;
            /** @description Its name for people. */
            title: string;
            /** @description Whether it works with the account of the operator. */
            usesOperatorsAccount: boolean;
            version: string;
        };
        /** @description Fields to change. A field that is not named keeps its value, and null empties one. */
        SaveAccount: {
            fields: {
                [key: string]: string | null;
            };
        };
        /** @description An account beside the first one: its label, and fields to change. A field that is not named keeps its value, and null empties one. */
        SaveMoreAccount: {
            fields: {
                [key: string]: string | null;
            };
            label: string;
        };
        /** @description All settings of a plugin. A setting that is missing goes back to its default. */
        SaveSettings: {
            settings: {
                [key: string]: string | number | boolean;
            };
        };
        /** @description What the check of the last change found. */
        SettingsCheck: {
            /** @description What is wrong, when it failed. */
            message: string | null;
            /** @enum {string} */
            state: "waiting" | "passed" | "failed";
        };
        /** @description What to do with a part. */
        SwitchPart: {
            on: boolean;
        };
    };
    responses: never;
    parameters: never;
    requestBodies: never;
    headers: never;
    pathItems: never;
}
export type $defs = Record<string, never>;
export interface operations {
    listModules: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Module"][];
                };
            };
        };
    };
    switchModule: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SwitchPart"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Module"];
                };
            };
        };
    };
    listPlugins: {
        parameters: {
            query?: never;
            header?: never;
            path?: never;
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"][];
                };
            };
        };
    };
    switchPlugin: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SwitchPart"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"];
                };
            };
        };
    };
    removePluginAccount: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"];
                };
            };
        };
    };
    savePluginAccount: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SaveAccount"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"];
                };
            };
        };
    };
    addPluginAccount: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SaveMoreAccount"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"];
                };
            };
        };
    };
    removePluginMoreAccount: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                accountId: string;
                id: string;
            };
            cookie?: never;
        };
        requestBody?: never;
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"];
                };
            };
        };
    };
    savePluginMoreAccount: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                accountId: string;
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SaveMoreAccount"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"];
                };
            };
        };
    };
    savePluginSettings: {
        parameters: {
            query?: never;
            header?: never;
            path: {
                id: string;
            };
            cookie?: never;
        };
        requestBody: {
            content: {
                "application/json": components["schemas"]["SaveSettings"];
            };
        };
        responses: {
            200: {
                headers: {
                    [name: string]: unknown;
                };
                content: {
                    "application/json": components["schemas"]["Plugin"];
                };
            };
        };
    };
}
