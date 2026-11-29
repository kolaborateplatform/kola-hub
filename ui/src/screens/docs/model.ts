// Turns the editable page into the document model and back. Data only ever goes in through
// createElement and textContent, never as HTML.

import type { Block, Document, ListItem, Span } from "./types.js";

const MAX_LEVEL = 6;
const BREAK = "\u0000";
const SAFE_LINK = /^(https?:\/\/|mailto:)[^\s]+$/i;

export function isSafeLink(address: string): boolean {
  return SAFE_LINK.test(address);
}

export const spansText = (spans: Span[]): string => spans.map((s) => s.text).join("");

export function isEmptyBlock(block: Block): boolean {
  if (block.type === "heading" || block.type === "paragraph") return spansText(block.spans).trim() === "";
  if (block.type === "list") return block.items.length === 0;
  return false;
}

/** The engine drops empty blocks, so its block numbers skip them. This maps its number to ours. */
export function pageIndexOf(doc: Document, engineBlock: number): number {
  let seen = -1;
  for (let i = 0; i < doc.blocks.length; i++) {
    if (!isEmptyBlock(doc.blocks[i])) seen += 1;
    if (seen === engineBlock) return i;
  }
  return Math.max(0, doc.blocks.length - 1);
}

// ---- Page to model ----

interface Fmt {
  bold: boolean;
  italic: boolean;
  link?: string;
}

function cleanText(text: string): string {
  return text.replace(/[ ]/g, " ").replace(/[​﻿\u0000]/g, "");
}

function pushSpan(out: Span[], text: string, fmt: Fmt): void {
  if (text === "") return;
  const span: Span = { text };
  if (fmt.bold) span.bold = true;
  if (fmt.italic) span.italic = true;
  if (fmt.link) span.link = fmt.link;
  const last = out[out.length - 1];
  if (
    last &&
    last.text !== BREAK &&
    text !== BREAK &&
    !!last.bold === !!span.bold &&
    !!last.italic === !!span.italic &&
    last.link === span.link
  ) {
    last.text += text;
    return;
  }
  out.push(span);
}

function isBlockTag(tag: string): boolean {
  return /^(P|DIV|H[1-6]|UL|OL|LI|TABLE|FIGURE|BLOCKQUOTE|PRE)$/.test(tag);
}

function collectInline(node: Node, fmt: Fmt, out: Span[]): void {
  if (node.nodeType === Node.TEXT_NODE) {
    pushSpan(out, cleanText(node.textContent ?? ""), fmt);
    return;
  }
  if (!(node instanceof HTMLElement)) return;
  const tag = node.tagName;
  if (tag === "BR") {
    pushSpan(out, BREAK, fmt);
    return;
  }
  if (tag === "UL" || tag === "OL" || tag === "TABLE" || tag === "FIGURE") return;
  const next: Fmt = { ...fmt };
  const weight = node.style.fontWeight;
  if (tag === "B" || tag === "STRONG" || weight === "bold" || Number(weight) >= 600) next.bold = true;
  if (tag === "I" || tag === "EM" || node.style.fontStyle === "italic") next.italic = true;
  if (tag === "A") {
    const href = node.getAttribute("href") ?? "";
    if (isSafeLink(href)) next.link = href;
  }
  for (const child of Array.from(node.childNodes)) collectInline(child, next, out);
}

function inlineOf(node: Node): Span[] {
  const out: Span[] = [];
  collectInline(node, { bold: false, italic: false }, out);
  return out;
}

/** A lone break at the end of a line is only the browser keeping the line open. */
function withoutEdgeBreaks(spans: Span[]): Span[] {
  let from = 0;
  let to = spans.length;
  while (from < to && spans[from].text === BREAK) from++;
  while (to > from && spans[to - 1].text === BREAK) to--;
  return spans.slice(from, to);
}

function flatSpans(spans: Span[]): Span[] {
  const out: Span[] = [];
  for (const s of withoutEdgeBreaks(spans)) {
    if (s.text === BREAK) pushSpan(out, " ", { bold: false, italic: false });
    else out.push(s);
  }
  return out;
}

function splitLines(spans: Span[]): Span[][] {
  const lines: Span[][] = [[]];
  for (const s of spans) {
    if (s.text === BREAK) lines.push([]);
    else lines[lines.length - 1].push(s);
  }
  return lines;
}

function parseList(node: HTMLElement): Block {
  const ordered = node.tagName === "OL";
  const start = ordered ? Math.max(1, Number.parseInt(node.getAttribute("start") ?? "1", 10) || 1) : 1;
  const items: ListItem[] = [];
  for (const li of Array.from(node.children)) {
    if (!(li instanceof HTMLElement) || li.tagName !== "LI") continue;
    const children: Block[] = [];
    for (const child of Array.from(li.children)) {
      if (child instanceof HTMLElement && (child.tagName === "UL" || child.tagName === "OL")) {
        children.push(parseList(child));
      }
    }
    const item: ListItem = { spans: flatSpans(inlineOf(li)) };
    if (children.length > 0) item.children = children;
    items.push(item);
  }
  return { type: "list", ordered, start, items };
}

function parseTable(node: HTMLElement): Block {
  const rows: Span[][][] = [];
  for (const tr of Array.from(node.querySelectorAll("tr"))) {
    rows.push(Array.from(tr.children).map((cell) => flatSpans(inlineOf(cell))));
  }
  const header = rows.shift() ?? [];
  return { type: "table", header, rows };
}

function pushParagraphs(out: Block[], spans: Span[]): void {
  const trimmed = spans.length > 0 && spans[spans.length - 1].text === BREAK ? spans.slice(0, -1) : spans;
  for (const line of splitLines(trimmed)) out.push({ type: "paragraph", spans: line });
}

function parseNode(node: Node, out: Block[]): void {
  if (node.nodeType === Node.TEXT_NODE) {
    const spans = inlineOf(node);
    if (spans.length > 0) pushParagraphs(out, spans);
    return;
  }
  if (!(node instanceof HTMLElement)) return;
  const tag = node.tagName;
  const heading = /^H([1-6])$/.exec(tag);
  if (heading) {
    out.push({ type: "heading", level: Math.min(MAX_LEVEL, Number(heading[1])), spans: flatSpans(inlineOf(node)) });
  } else if (tag === "UL" || tag === "OL") {
    out.push(parseList(node));
  } else if (tag === "TABLE") {
    out.push(parseTable(node));
  } else if (tag === "FIGURE") {
    const caption = node.querySelector("figcaption");
    out.push({
      type: "picture",
      name: node.dataset.name ?? "",
      alt: cleanText(caption?.textContent ?? "").trim(),
    });
  } else if (node.dataset.kind === "pagebreak") {
    out.push({ type: "pageBreak" });
  } else if (Array.from(node.children).some((c) => isBlockTag(c.tagName))) {
    // A wrapper the browser made around several blocks: read what is inside.
    for (const child of Array.from(node.childNodes)) parseNode(child, out);
  } else {
    pushParagraphs(out, inlineOf(node));
  }
}

export function parseEditor(root: HTMLElement): Document {
  const blocks: Block[] = [];
  for (const child of Array.from(root.childNodes)) parseNode(child, blocks);
  return { blocks: blocks.filter((b) => !(b.type === "picture" && b.name === "")) };
}

// ---- Model to page ----

function appendSpans(parent: HTMLElement, spans: Span[]): void {
  for (const span of spans) {
    let node: Node = document.createTextNode(span.text);
    if (span.italic) {
      const em = document.createElement("em");
      em.appendChild(node);
      node = em;
    }
    if (span.bold) {
      const strong = document.createElement("strong");
      strong.appendChild(node);
      node = strong;
    }
    if (span.link && isSafeLink(span.link)) {
      const a = document.createElement("a");
      a.setAttribute("href", span.link);
      a.title = span.link;
      a.appendChild(node);
      node = a;
    }
    parent.appendChild(node);
  }
  if (parent.childNodes.length === 0) parent.appendChild(document.createElement("br"));
}

function listElement(block: Extract<Block, { type: "list" }>): HTMLElement {
  const list = document.createElement(block.ordered ? "ol" : "ul");
  if (block.ordered && block.start !== 1) list.setAttribute("start", String(block.start));
  for (const item of block.items) {
    const li = document.createElement("li");
    appendSpans(li, item.spans);
    for (const child of item.children ?? []) {
      if (child.type === "list") li.appendChild(listElement(child));
    }
    list.appendChild(li);
  }
  return list;
}

function cell(tag: "th" | "td", spans: Span[]): HTMLElement {
  const c = document.createElement(tag);
  appendSpans(c, spans);
  return c;
}

export function blockElement(block: Block, pageBreakLabel: string, captionHint: string): HTMLElement {
  switch (block.type) {
    case "heading": {
      const h = document.createElement(`h${Math.min(MAX_LEVEL, Math.max(1, block.level))}`);
      appendSpans(h, block.spans);
      return h;
    }
    case "paragraph": {
      const p = document.createElement("p");
      appendSpans(p, block.spans);
      return p;
    }
    case "list":
      return listElement(block);
    case "table": {
      const table = document.createElement("table");
      const head = document.createElement("tr");
      for (const spans of block.header) head.appendChild(cell("th", spans));
      table.appendChild(head);
      for (const row of block.rows) {
        const tr = document.createElement("tr");
        for (const spans of row) tr.appendChild(cell("td", spans));
        table.appendChild(tr);
      }
      return table;
    }
    case "picture": {
      const figure = document.createElement("figure");
      figure.className = "docs-figure";
      figure.contentEditable = "false";
      figure.dataset.name = block.name;
      figure.appendChild(document.createElement("img")).alt = block.alt;
      const caption = document.createElement("figcaption");
      caption.contentEditable = "true";
      caption.dataset.placeholder = captionHint;
      caption.textContent = block.alt;
      figure.appendChild(caption);
      return figure;
    }
    case "pageBreak": {
      const div = document.createElement("div");
      div.className = "docs-pagebreak";
      div.contentEditable = "false";
      div.dataset.kind = "pagebreak";
      div.textContent = pageBreakLabel;
      return div;
    }
  }
}

export function renderBlocks(root: HTMLElement, doc: Document, pageBreakLabel: string, captionHint: string): void {
  root.textContent = "";
  for (const block of doc.blocks) root.appendChild(blockElement(block, pageBreakLabel, captionHint));
  if (root.childNodes.length === 0) {
    const p = document.createElement("p");
    p.appendChild(document.createElement("br"));
    root.appendChild(p);
  }
}

// ---- Caret ----

export interface Point {
  block: number;
  offset: number;
}

export interface Selected {
  anchor: Point;
  focus: Point;
}

function topChild(root: HTMLElement, node: Node): number {
  let cur: Node | null = node;
  while (cur && cur.parentNode !== root) cur = cur.parentNode;
  return cur ? Array.from(root.childNodes).indexOf(cur as ChildNode) : -1;
}

function pointOf(root: HTMLElement, node: Node, offset: number): Point | null {
  const block = topChild(root, node);
  if (block < 0) return null;
  const range = document.createRange();
  range.setStart(root.childNodes[block], 0);
  range.setEnd(node, offset);
  return { block, offset: range.toString().length };
}

export function readSelection(root: HTMLElement): Selected | null {
  const sel = window.getSelection();
  if (!sel || sel.rangeCount === 0 || !sel.anchorNode || !sel.focusNode) return null;
  if (!root.contains(sel.anchorNode) || !root.contains(sel.focusNode)) return null;
  const anchor = pointOf(root, sel.anchorNode, sel.anchorOffset);
  const focus = pointOf(root, sel.focusNode, sel.focusOffset);
  return anchor && focus ? { anchor, focus } : null;
}

function nodeAt(root: HTMLElement, point: Point): [Node, number] {
  const top = root.childNodes[Math.min(point.block, root.childNodes.length - 1)];
  if (!top) return [root, 0];
  const walker = document.createTreeWalker(top, NodeFilter.SHOW_TEXT);
  let left = point.offset;
  let last: Text | null = null;
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const text = n as Text;
    last = text;
    if (left <= text.length) return [text, left];
    left -= text.length;
  }
  return last ? [last, last.length] : [top, 0];
}

export function writeSelection(root: HTMLElement, sel: Selected): void {
  const live = window.getSelection();
  if (!live || root.childNodes.length === 0) return;
  const [an, ao] = nodeAt(root, sel.anchor);
  const [fn, fo] = nodeAt(root, sel.focus);
  live.setBaseAndExtent(an, ao, fn, fo);
}

/** Which top level block holds the caret, or the last one. */
export function currentBlock(root: HTMLElement, sel: Selected | null): number {
  return sel ? Math.max(sel.anchor.block, sel.focus.block) : root.childNodes.length - 1;
}
