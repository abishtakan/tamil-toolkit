/** Minimal in-memory stand-in for the Office.js Word API used by the adapter tests. */

export const run = (text: string) => `<w:r><w:t>${text}</w:t></w:r>`;
export const pkg = (body: string) =>
  `<pkg:package><pkg:part pkg:name="/word/document.xml"><pkg:xmlData><w:document><w:body>${body}</w:body></w:document></pkg:xmlData></pkg:part></pkg:package>`;

const bodyOf = (xml: string) => xml.slice(xml.indexOf("<w:body>") + 8, xml.lastIndexOf("</w:body>"));
const plainOf = (xml: string) => [...xml.matchAll(/<w:t(?:\s[^>]*)?>([^<]*)<\/w:t>/g)].map((m) => m[1]).join("");
const splitParagraphs = (body: string) => body.match(/<w:p[ >][\s\S]*?<\/w:p>/g) ?? [];

interface Para { xml: string }

export class FakeWord {
  writes = 0;
  failWrites = false;
  private paras: Para[];
  private cursor = { p: 0, off: 0 };
  private all = false;
  private table: { rows: string[]; values: string[][] } | null = null;

  constructor(paragraphs: string[]) {
    this.paras = paragraphs.map((s) => ({ xml: s.startsWith("<w:p") ? s : `<w:p>${run(s)}</w:p>` }));
    this.cursor = { p: 0, off: this.paras.length ? plainOf(this.paras[0].xml).length : 0 };
  }

  text(i: number): string { return plainOf(this.paras[i].xml); }
  plain(i: number): string { return this.text(i); }
  xml(): string[] { return this.paras.map((p) => p.xml); }
  selectAll(): void { this.all = true; }
  moveCursor(p: number, off: number): void { this.cursor = { p, off }; }
  setTable(rows: string[], values: string[][]): void { this.table = { rows, values }; }
  tableRows(): string[] { return this.table!.rows; }

  type(s: string): void {
    const { p, off } = this.cursor;
    const t = this.text(p);
    this.setText(this.paras[p], t.slice(0, off) + s + t.slice(off));
    this.cursor.off = off + s.length;
  }

  private setText(para: Para, text: string): void {
    para.xml = `<w:p><w:r><w:t>${text}</w:t></w:r></w:p>`;
  }

  private range(para: Para, start: number, end: number | null): any {
    const fake = this;
    const stop = () => end ?? plainOf(para.xml).length;
    return {
      para,
      start,
      get end() { return stop(); },
      get text() { return plainOf(para.xml).slice(start, stop()); },
      font: {},
      load() {},
      select() { fake.cursor = { p: fake.paras.indexOf(para), off: stop() }; },
      expandTo: (o: any) => this.range(para, Math.min(start, o.start), Math.max(stop(), o.end)),
      search: (q: string) => {
        const hay = plainOf(para.xml).slice(start, stop());
        const items: any[] = [];
        for (let i = hay.indexOf(q); i >= 0; i = hay.indexOf(q, i + q.length)) {
          items.push(this.range(para, start + i, start + i + q.length));
        }
        return { items, load() {} };
      },
      insertText: (s: string) => {
        this.writes++;
        const t = plainOf(para.xml);
        this.setText(para, t.slice(0, start) + s + t.slice(stop()));
        return this.range(para, start, start + s.length);
      },
      getOoxml: () => ({ value: pkg(para.xml) }),
      insertOoxml: (xml: string) => {
        this.writes++;
        if (this.failWrites) throw new Error("insert failed");
        para.xml = splitParagraphs(bodyOf(xml)).join("");
      },
    };
  }

  private paragraph(para: Para): any {
    const fake = this;
    return {
      para,
      tableNestingLevel: 0,
      get text() { return plainOf(para.xml); },
      load() {},
      getRange: (loc?: string) => {
        const range = loc === "Start" ? this.range(para, 0, 0) : this.range(para, 0, null);
        range.compareLocationWith = (o: any) => ({ value: o.para === para ? "Equal" : "Before" });
        range.expandTo = (o: any) =>
          o.para === para ? this.range(para, 0, o.end) : fake.span(fake.paras.indexOf(para), fake.paras.indexOf(o.para));
        return range;
      },
      insertText(s: string) {
        fake.writes++;
        fake.setText(para, s);
      },
    };
  }

  private span(a: number, b: number): any {
    return {
      load() {},
      getOoxml: () => ({ value: pkg(this.paras.slice(a, b + 1).map((p) => p.xml).join("")) }),
      insertOoxml: (xml: string) => {
        this.writes++;
        this.paras.splice(a, b - a + 1, ...splitParagraphs(bodyOf(xml)).map((s) => ({ xml: s })));
      },
    };
  }

  private collection(paras: () => Para[]): any {
    const items = () => paras().map((p) => this.paragraph(p));
    return { get items() { return items(); }, load() {}, getFirst: () => items()[0] };
  }

  private tableObject(): any {
    const fake = this;
    const table = this.table!;
    return {
      isNullObject: false,
      load() {},
      get values() { return table.values; },
      set values(v: string[][]) {
        fake.writes++;
        table.rows = v.map((r) => `<w:tr>${r.map((c) => `<w:tc><w:p>${run(c)}</w:p></w:tc>`).join("")}</w:tr>`);
      },
      getRange: () => ({
        getOoxml: () => ({ value: pkg(`<w:tbl><w:tblPr/><w:tblGrid/>${table.rows.join("")}</w:tbl><w:p/>`) }),
        insertOoxml: (xml: string) => {
          fake.writes++;
          table.rows = bodyOf(xml).match(/<w:tr>[\s\S]*?<\/w:tr>/g) ?? [];
        },
      }),
    };
  }

  private context(): any {
    const fake = this;
    const selection = () => {
      const { p, off } = fake.cursor;
      const range = fake.paras.length ? fake.range(fake.paras[p], off, off) : { text: "", load() {} };
      if (fake.all) Object.defineProperty(range, "text", { get: () => fake.paras.map((x) => plainOf(x.xml)).join("\n") });
      if (fake.all) range.getOoxml = () => ({ value: pkg(fake.paras.map((x) => x.xml).join("")) });
      if (fake.all) {
        range.insertOoxml = () => {
          fake.writes++;
          if (fake.failWrites) throw new Error("insert failed");
        };
      }
      range.paragraphs = fake.collection(() => (fake.all ? fake.paras : [fake.paras[fake.cursor.p]]));
      range.tables = { items: fake.table ? [fake.tableObject()] : [], load() {} };
      return range;
    };
    return {
      sync: async () => {},
      trackedObjects: { add() {}, remove() {} },
      document: {
        getSelection: selection,
        body: {
          paragraphs: fake.collection(() => fake.paras),
          get text() { return fake.paras.map((x) => plainOf(x.xml)).join("\n"); },
          load() {},
          getOoxml: () => ({ value: pkg(fake.paras.map((x) => x.xml).join("")) }),
        },
      },
    };
  }

  api = {
    run: async (first: any, second?: any) => (second ?? first)(this.context()),
    RangeLocation: { start: "Start", content: "Content", whole: "Whole" },
    InsertLocation: { replace: "Replace", after: "After" },
    SelectionMode: { end: "End" },
    HeaderFooterType: { primary: "Primary" },
  };
}
