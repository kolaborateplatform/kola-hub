export type MockHandler = (args: Record<string, unknown>) => unknown;
export type MockHandlers = Record<string, MockHandler>;
