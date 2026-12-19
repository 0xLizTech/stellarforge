/**
 * Pluggable Logger interface for the StellarForge TypeScript SDK.
 */
export interface Logger {
  debug(message: string, ...args: unknown[]): void;
  info(message: string, ...args: unknown[]): void;
  warn(message: string, ...args: unknown[]): void;
  error(message: string, ...args: unknown[]): void;
}

/**
 * A silent logger that discards all log events (default for the SDK).
 */
export class SilentLogger implements Logger {
  /** Discards a debug message. */
  debug(_message: string, ..._args: unknown[]): void {}
  /** Discards an info message. */
  info(_message: string, ..._args: unknown[]): void {}
  /** Discards a warning. */
  warn(_message: string, ..._args: unknown[]): void {}
  /** Discards an error message. */
  error(_message: string, ..._args: unknown[]): void {}
}
