// Host for the Solid universal transform. Record tree edits before adding a native renderer.
import { createRenderer } from "solid-js/universal";

export const edits = [];
function node(tag, value) {
  edits.push(["create", tag]);
  return { tag, value, children: [], props: {}, parent: undefined };
}
function detach(parent, child) {
  const index = parent.children.indexOf(child);
  if (index < 0) throw new Error("Unknown child");
  parent.children.splice(index, 1);
  child.parent = undefined;
}
export const { render, createElement, createTextNode, insert, insertNode, setProp, effect } =
  createRenderer({
    createElement: node,
    createTextNode: (value) => node("#text", value),
    isTextNode: (child) => child.tag === "#text",
    replaceText(child, value) {
      child.value = value;
      edits.push(["replaceText", value]);
    },
    setProperty(child, name, value) {
      child.props[name] = value;
      edits.push(["setProperty", name]);
    },
    insertNode(parent, child, anchor) {
      if (child === anchor) return;
      if (child.parent) detach(child.parent, child);
      const index = anchor ? parent.children.indexOf(anchor) : parent.children.length;
      if (index < 0) throw new Error("Unknown anchor");
      parent.children.splice(index, 0, child);
      child.parent = parent;
      edits.push(["insert", child.tag]);
    },
    removeNode(parent, child) {
      detach(parent, child);
      edits.push(["remove", child.tag]);
    },
    getParentNode: (child) => child.parent,
    getFirstChild: (parent) => parent.children[0],
    getNextSibling(child) {
      const siblings = child.parent.children;
      return siblings[siblings.indexOf(child) + 1];
    },
  });
export { createComponent } from "solid-js";
