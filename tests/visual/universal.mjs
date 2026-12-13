// Run from the repo root with Node 24: node --conditions=browser tests/visual/universal.mjs
import assert from "node:assert/strict";
import { transformSync } from "@babel/core";
import { createSignal, createMemo, Index } from "solid-js";
import { createFixtures } from "./fixtures.ts";
import { createMarkdownParser } from "../../src/components/markdown/parse.ts";
import { createElement, edits, render } from "./memory-renderer.mjs";

// Compile a small TSX view against a non-DOM host. The compiler only sees this
// local template. All message content is passed to the component as data.
const template = `export default function Reply(props: { blocks: () => unknown[], Index: any }) {
  return <column><props.Index each={props.blocks()}>{block => <richtext block={block()} />}</props.Index></column>;
}`;
const { code } = transformSync(template, {
  filename: "Reply.tsx",
  presets: [
    [
      "babel-preset-solid",
      { generate: "universal", moduleName: new URL("./memory-renderer.mjs", import.meta.url).href },
    ],
    "@babel/preset-typescript",
  ],
  babelrc: false,
  configFile: false,
});
const { default: Reply } = await import(
  `data:text/javascript;base64,${Buffer.from(code).toString("base64")}`
);
const fixtures = createFixtures(new URLSearchParams("scenario=transcript"));
const message = fixtures.session("s-transcript").session.messages.find((item) => item.id === "m4");
const parse = createMarkdownParser();
const source = message.blocks[0].text;
const [body, update] = createSignal(source);
const root = createElement("root");
const dispose = render(() => Reply({ blocks: createMemo(() => parse(body())), Index }), root);
const column = root.children[0];
const history = column.children.slice();
assert.deepEqual(
  history.map((child) => child.props.block.kind),
  ["heading", "paragraph", "list", "code", "table"],
);
update(source + "\n\nNext");
const tail = column.children.at(-1);
assert.equal(column.children.length, history.length + 1);
edits.length = 0;
update(source + "\n\nNext step");
assert.deepEqual(edits, [["setProperty", "block"]]);
assert.equal(column.children.at(-1), tail);
assert.deepEqual(tail.props.block, { kind: "paragraph", lines: ["Next step"] });
history.forEach((child, i) => assert.equal(child, column.children[i]));
console.log({ preservedBlocks: history.length, edits });
dispose();
