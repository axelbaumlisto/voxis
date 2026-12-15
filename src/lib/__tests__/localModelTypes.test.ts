import { describe, expectTypeOf, it } from "vitest";
import type {
  CatalogRefreshResult as CommandsCatalogRefreshResult,
  LocalModelCapabilities as CommandsLocalModelCapabilities,
  LocalModelError as CommandsLocalModelError,
  LocalModelInfo as CommandsLocalModelInfo,
  LocalModelInstallOutcome as CommandsLocalModelInstallOutcome,
  LocalModelProgress,
  LocalModelStatus as CommandsLocalModelStatus,
} from "../commands";
import type {
  CatalogRefreshResult as BindingsCatalogRefreshResult,
  LocalModelCapabilities as BindingsLocalModelCapabilities,
  LocalModelError as BindingsLocalModelError,
  LocalModelInfo as BindingsLocalModelInfo,
  LocalModelInstallOutcome as BindingsLocalModelInstallOutcome,
  LocalModelStatus as BindingsLocalModelStatus,
} from "../../bindings";

// Compile-time only: `expectTypeOf` assertions are checked by `tsc` (vitest
// does not typecheck test files), so a drift between the hand-written DTOs in
// commands.ts and the specta-generated types in bindings.ts only fails here.
describe("local model command types match generated bindings", () => {
  it("LocalModelInfo", () => {
    expectTypeOf<CommandsLocalModelInfo>().toEqualTypeOf<BindingsLocalModelInfo>();
  });

  it("LocalModelStatus", () => {
    expectTypeOf<CommandsLocalModelStatus>().toEqualTypeOf<BindingsLocalModelStatus>();
  });

  it("LocalModelCapabilities", () => {
    expectTypeOf<CommandsLocalModelCapabilities>().toEqualTypeOf<BindingsLocalModelCapabilities>();
  });

  it("LocalModelInstallOutcome", () => {
    expectTypeOf<CommandsLocalModelInstallOutcome>().toEqualTypeOf<BindingsLocalModelInstallOutcome>();
  });

  it("LocalModelError", () => {
    expectTypeOf<CommandsLocalModelError>().toEqualTypeOf<BindingsLocalModelError>();
  });

  it("CatalogRefreshResult", () => {
    expectTypeOf<CommandsCatalogRefreshResult>().toEqualTypeOf<BindingsCatalogRefreshResult>();
  });

  // `local-model-progress` is a Tauri event payload, not a command DTO, so
  // specta does not generate a bindings.ts type for it; pin its shape here.
  it("LocalModelProgress", () => {
    expectTypeOf<LocalModelProgress>().toEqualTypeOf<{
      id: string;
      bytes: number;
      total: number;
    }>();
  });
});
