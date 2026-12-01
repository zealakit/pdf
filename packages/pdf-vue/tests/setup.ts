import { Window } from "happy-dom";

const win = new Window({ url: "https://localhost/" });
const g = globalThis as Record<string, unknown>;
g["window"] = win;
g["document"] = win.document;
g["HTMLElement"] = win.HTMLElement;
g["Element"] = win.Element;
g["Node"] = win.Node;
g["SVGElement"] = win.SVGElement;
g["KeyboardEvent"] = win.KeyboardEvent;
g["PointerEvent"] = win.PointerEvent ?? win.MouseEvent;
g["getComputedStyle"] = win.getComputedStyle.bind(win);
