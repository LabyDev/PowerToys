import globals from "globals";
import pluginJs from "@eslint/js";
import tseslint from "typescript-eslint";
import pluginReact from "eslint-plugin-react";
import reactHooks from "eslint-plugin-react-hooks";
import eslintConfigPrettier from "eslint-config-prettier";
import eslintPluginPrettierRecommended from "eslint-plugin-prettier/recommended";

/** @type {import('eslint').Linter.Config[]} */
export default [
  {
    ignores: [
      "dist",
      "release",
      "src-tauri/target",
      "src-tauri/gen",
      "node_modules",
      "docs/plans",
    ],
  },
  { files: ["**/*.{js,mjs,cjs,ts,jsx,tsx}"] },
  { languageOptions: { globals: globals.browser } },
  pluginJs.configs.recommended,
  ...tseslint.configs.recommended,
  pluginReact.configs.flat.recommended,
  pluginReact.configs.flat["jsx-runtime"],
  reactHooks.configs.flat["recommended-latest"],
  eslintConfigPrettier,
  eslintPluginPrettierRecommended,
  {
    // "detect" crashes eslint-plugin-react on eslint 10; keep in sync with package.json.
    settings: { react: { version: "19.3" } },
    rules: {
      "react/react-in-jsx-scope": "off",
      "@typescript-eslint/no-explicit-any": "off",
      // Only relevant with the React Compiler (auto-memoization at build time), which this
      // project does not use. It flags hooks like TanStack's useVirtualizer that the compiler
      // would have to skip. Turn back on if the compiler is ever added.
      "react-hooks/incompatible-library": "off",
    },
  },
];
