// Lucide icons (https://lucide.dev, ISC licence, below) for the hub, as the design mockup draws
// them (docs/design/hub-mock.html). The page loads nothing from the network, so the icons it uses
// are copied in here (tools/lucide-icons adds one). They are drawn on canvases, as ui.js's own
// glyphs are: Servo rasterises new SVG asynchronously, and the first frame after one is inserted
// paints its window white. SVG path data is turned into canvas calls here (no Path2D).
// Plain browser JS; a global in the page, module.exports in Node.
//
// ISC License. Copyright (c) for portions of Lucide are held by Cole Bemis 2013-2022 as part of
// Feather (MIT). All other copyright (c) for Lucide are held by Lucide Contributors 2022.
// Permission to use, copy, modify, and/or distribute this software for any purpose with or without
// fee is hereby granted, provided that the above copyright notice and this permission notice appear
// in all copies. THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
// REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS. IN NO
// EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR
// ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF
// CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR
// PERFORMANCE OF THIS SOFTWARE.
const axidpsLucide = (() => {
  // name -> its elements, [tag, attrs], on Lucide's 24-unit grid. Written by tools/lucide-icons.
  // <icons lucide="0.344.0">
  const ICONS = {
    "activity": [["path",{"d":"M22 12h-4l-3 9L9 3l-3 9H2"}]],
    "alert-triangle": [["path",{"d":"m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3Z"}],["path",{"d":"M12 9v4"}],["path",{"d":"M12 17h.01"}]],
    "arrow-down-circle": [["circle",{"cx":"12","cy":"12","r":"10"}],["path",{"d":"M12 8v8"}],["path",{"d":"m8 12 4 4 4-4"}]],
    "bar-chart-3": [["path",{"d":"M3 3v18h18"}],["path",{"d":"M18 17V9"}],["path",{"d":"M13 17V5"}],["path",{"d":"M8 17v-3"}]],
    "bell": [["path",{"d":"M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"}],["path",{"d":"M10.3 21a1.94 1.94 0 0 0 3.4 0"}]],
    "castle": [["path",{"d":"M22 20v-9H2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2Z"}],["path",{"d":"M18 11V4H6v7"}],["path",{"d":"M15 22v-4a3 3 0 0 0-3-3v0a3 3 0 0 0-3 3v4"}],["path",{"d":"M22 11V9"}],["path",{"d":"M2 11V9"}],["path",{"d":"M6 4V2"}],["path",{"d":"M18 4V2"}],["path",{"d":"M10 4V2"}],["path",{"d":"M14 4V2"}]],
    "check": [["path",{"d":"M20 6 9 17l-5-5"}]],
    "check-circle-2": [["circle",{"cx":"12","cy":"12","r":"10"}],["path",{"d":"m9 12 2 2 4-4"}]],
    "chevron-down": [["path",{"d":"m6 9 6 6 6-6"}]],
    "chevron-left": [["path",{"d":"m15 18-6-6 6-6"}]],
    "chevron-right": [["path",{"d":"m9 18 6-6-6-6"}]],
    "chevrons-up-down": [["path",{"d":"m7 15 5 5 5-5"}],["path",{"d":"m7 9 5-5 5 5"}]],
    "circle-dot": [["circle",{"cx":"12","cy":"12","r":"10"}],["circle",{"cx":"12","cy":"12","r":"1"}]],
    "columns-3": [["rect",{"width":"18","height":"18","x":"3","y":"3","rx":"2"}],["path",{"d":"M9 3v18"}],["path",{"d":"M15 3v18"}]],
    "copy": [["rect",{"width":"14","height":"14","x":"8","y":"8","rx":"2","ry":"2"}],["path",{"d":"M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"}]],
    "crosshair": [["circle",{"cx":"12","cy":"12","r":"10"}],["line",{"x1":"22","x2":"18","y1":"12","y2":"12"}],["line",{"x1":"6","x2":"2","y1":"12","y2":"12"}],["line",{"x1":"12","x2":"12","y1":"6","y2":"2"}],["line",{"x1":"12","x2":"12","y1":"22","y2":"18"}]],
    "download": [["path",{"d":"M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"}],["polyline",{"points":"7 10 12 15 17 10"}],["line",{"x1":"12","x2":"12","y1":"15","y2":"3"}]],
    "external-link": [["path",{"d":"M15 3h6v6"}],["path",{"d":"M10 14 21 3"}],["path",{"d":"M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"}]],
    "eye": [["path",{"d":"M2 12s3-7 10-7 10 7 10 7-3 7-10 7-10-7-10-7Z"}],["circle",{"cx":"12","cy":"12","r":"3"}]],
    "file-plus-2": [["path",{"d":"M4 22h14a2 2 0 0 0 2-2V7l-5-5H6a2 2 0 0 0-2 2v4"}],["path",{"d":"M14 2v4a2 2 0 0 0 2 2h4"}],["path",{"d":"M3 15h6"}],["path",{"d":"M6 12v6"}]],
    "gauge": [["path",{"d":"m12 14 4-4"}],["path",{"d":"M3.34 19a10 10 0 1 1 17.32 0"}]],
    "globe": [["circle",{"cx":"12","cy":"12","r":"10"}],["path",{"d":"M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20"}],["path",{"d":"M2 12h20"}]],
    "grip-vertical": [["circle",{"cx":"9","cy":"12","r":"1"}],["circle",{"cx":"9","cy":"5","r":"1"}],["circle",{"cx":"9","cy":"19","r":"1"}],["circle",{"cx":"15","cy":"12","r":"1"}],["circle",{"cx":"15","cy":"5","r":"1"}],["circle",{"cx":"15","cy":"19","r":"1"}]],
    "hammer": [["path",{"d":"m15 12-8.373 8.373a1 1 0 1 1-3-3L12 9"}],["path",{"d":"m18 15 4-4"}],["path",{"d":"m21.5 11.5-1.914-1.914A2 2 0 0 1 19 8.172V7l-2.26-2.26a6 6 0 0 0-4.202-1.756L9 2.96l.92.82A6.18 6.18 0 0 1 12 8.4V10l2 2h1.172a2 2 0 0 1 1.414.586L18.5 14.5"}]],
    "history": [["path",{"d":"M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"}],["path",{"d":"M3 3v5h5"}],["path",{"d":"M12 7v5l4 2"}]],
    "info": [["circle",{"cx":"12","cy":"12","r":"10"}],["path",{"d":"M12 16v-4"}],["path",{"d":"M12 8h.01"}]],
    "key-round": [["path",{"d":"M2 18v3c0 .6.4 1 1 1h4v-3h3v-3h2l1.4-1.4a6.5 6.5 0 1 0-4-4Z"}],["circle",{"cx":"16.5","cy":"7.5","r":".5","fill":"currentColor"}]],
    "keyboard": [["path",{"d":"M10 8h.01"}],["path",{"d":"M12 12h.01"}],["path",{"d":"M14 8h.01"}],["path",{"d":"M16 12h.01"}],["path",{"d":"M18 8h.01"}],["path",{"d":"M6 8h.01"}],["path",{"d":"M7 16h10"}],["path",{"d":"M8 12h.01"}],["rect",{"x":"2","y":"4","width":"20","height":"16","rx":"2"}]],
    "layers": [["path",{"d":"m12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z"}],["path",{"d":"m22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65"}],["path",{"d":"m22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65"}]],
    "layout-dashboard": [["rect",{"width":"7","height":"9","x":"3","y":"3","rx":"1"}],["rect",{"width":"7","height":"5","x":"14","y":"3","rx":"1"}],["rect",{"width":"7","height":"9","x":"14","y":"12","rx":"1"}],["rect",{"width":"7","height":"5","x":"3","y":"16","rx":"1"}]],
    "layout-grid": [["rect",{"width":"7","height":"7","x":"3","y":"3","rx":"1"}],["rect",{"width":"7","height":"7","x":"14","y":"3","rx":"1"}],["rect",{"width":"7","height":"7","x":"14","y":"14","rx":"1"}],["rect",{"width":"7","height":"7","x":"3","y":"14","rx":"1"}]],
    "list": [["line",{"x1":"8","x2":"21","y1":"6","y2":"6"}],["line",{"x1":"8","x2":"21","y1":"12","y2":"12"}],["line",{"x1":"8","x2":"21","y1":"18","y2":"18"}],["line",{"x1":"3","x2":"3.01","y1":"6","y2":"6"}],["line",{"x1":"3","x2":"3.01","y1":"12","y2":"12"}],["line",{"x1":"3","x2":"3.01","y1":"18","y2":"18"}]],
    "loader-2": [["path",{"d":"M21 12a9 9 0 1 1-6.219-8.56"}]],
    "map": [["polygon",{"points":"3 6 9 3 15 6 21 3 21 18 15 21 9 18 3 21"}],["line",{"x1":"9","x2":"9","y1":"3","y2":"18"}],["line",{"x1":"15","x2":"15","y1":"6","y2":"21"}]],
    "map-pin": [["path",{"d":"M20 10c0 6-8 12-8 12s-8-6-8-12a8 8 0 0 1 16 0Z"}],["circle",{"cx":"12","cy":"10","r":"3"}]],
    "maximize-2": [["polyline",{"points":"15 3 21 3 21 9"}],["polyline",{"points":"9 21 3 21 3 15"}],["line",{"x1":"21","x2":"14","y1":"3","y2":"10"}],["line",{"x1":"3","x2":"10","y1":"21","y2":"14"}]],
    "minus": [["path",{"d":"M5 12h14"}]],
    "minus-circle": [["circle",{"cx":"12","cy":"12","r":"10"}],["path",{"d":"M8 12h8"}]],
    "mouse-pointer": [["path",{"d":"m3 3 7.07 16.97 2.51-7.39 7.39-2.51L3 3z"}],["path",{"d":"m13 13 6 6"}]],
    "mouse-pointer-2": [["path",{"d":"m4 4 7.07 17 2.51-7.39L21 11.07z"}]],
    "move": [["polyline",{"points":"5 9 2 12 5 15"}],["polyline",{"points":"9 5 12 2 15 5"}],["polyline",{"points":"15 19 12 22 9 19"}],["polyline",{"points":"19 9 22 12 19 15"}],["line",{"x1":"2","x2":"22","y1":"12","y2":"12"}],["line",{"x1":"12","x2":"12","y1":"2","y2":"22"}]],
    "package-check": [["path",{"d":"m16 16 2 2 4-4"}],["path",{"d":"M21 10V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l2-1.14"}],["path",{"d":"m7.5 4.27 9 5.15"}],["polyline",{"points":"3.29 7 12 12 20.71 7"}],["line",{"x1":"12","x2":"12","y1":"22","y2":"12"}]],
    "palette": [["circle",{"cx":"13.5","cy":"6.5","r":".5","fill":"currentColor"}],["circle",{"cx":"17.5","cy":"10.5","r":".5","fill":"currentColor"}],["circle",{"cx":"8.5","cy":"7.5","r":".5","fill":"currentColor"}],["circle",{"cx":"6.5","cy":"12.5","r":".5","fill":"currentColor"}],["path",{"d":"M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.926 0 1.648-.746 1.648-1.688 0-.437-.18-.835-.437-1.125-.29-.289-.438-.652-.438-1.125a1.64 1.64 0 0 1 1.668-1.668h1.996c3.051 0 5.555-2.503 5.555-5.554C21.965 6.012 17.461 2 12 2z"}]],
    "picture-in-picture-2": [["path",{"d":"M21 9V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v10c0 1.1.9 2 2 2h4"}],["rect",{"width":"10","height":"7","x":"12","y":"13","rx":"2"}]],
    "plug": [["path",{"d":"M12 22v-5"}],["path",{"d":"M9 8V2"}],["path",{"d":"M15 8V2"}],["path",{"d":"M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"}]],
    "plus": [["path",{"d":"M5 12h14"}],["path",{"d":"M12 5v14"}]],
    "plus-circle": [["circle",{"cx":"12","cy":"12","r":"10"}],["path",{"d":"M8 12h8"}],["path",{"d":"M12 8v8"}]],
    "puzzle": [["path",{"d":"M19.439 7.85c-.049.322.059.648.289.878l1.568 1.568c.47.47.706 1.087.706 1.704s-.235 1.233-.706 1.704l-1.611 1.611a.98.98 0 0 1-.837.276c-.47-.07-.802-.48-.968-.925a2.501 2.501 0 1 0-3.214 3.214c.446.166.855.497.925.968a.979.979 0 0 1-.276.837l-1.61 1.61a2.404 2.404 0 0 1-1.705.707 2.402 2.402 0 0 1-1.704-.706l-1.568-1.568a1.026 1.026 0 0 0-.877-.29c-.493.074-.84.504-1.02.968a2.5 2.5 0 1 1-3.237-3.237c.464-.18.894-.527.967-1.02a1.026 1.026 0 0 0-.289-.877l-1.568-1.568A2.402 2.402 0 0 1 1.998 12c0-.617.236-1.234.706-1.704L4.23 8.77c.24-.24.581-.353.917-.303.515.077.877.528 1.073 1.01a2.5 2.5 0 1 0 3.259-3.259c-.482-.196-.933-.558-1.01-1.073-.05-.336.062-.676.303-.917l1.525-1.525A2.402 2.402 0 0 1 12 1.998c.617 0 1.234.236 1.704.706l1.568 1.568c.23.23.556.338.877.29.493-.074.84-.504 1.02-.968a2.5 2.5 0 1 1 3.237 3.237c-.464.18-.894.527-.967 1.02Z"}]],
    "radio": [["path",{"d":"M4.9 19.1C1 15.2 1 8.8 4.9 4.9"}],["path",{"d":"M7.8 16.2c-2.3-2.3-2.3-6.1 0-8.5"}],["circle",{"cx":"12","cy":"12","r":"2"}],["path",{"d":"M16.2 7.8c2.3 2.3 2.3 6.1 0 8.5"}],["path",{"d":"M19.1 4.9C23 8.8 23 15.1 19.1 19"}]],
    "refresh-cw": [["path",{"d":"M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8"}],["path",{"d":"M21 3v5h-5"}],["path",{"d":"M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16"}],["path",{"d":"M8 16H3v5"}]],
    "repeat": [["path",{"d":"m17 2 4 4-4 4"}],["path",{"d":"M3 11v-1a4 4 0 0 1 4-4h14"}],["path",{"d":"m7 22-4-4 4-4"}],["path",{"d":"M21 13v1a4 4 0 0 1-4 4H3"}]],
    "scan-face": [["path",{"d":"M3 7V5a2 2 0 0 1 2-2h2"}],["path",{"d":"M17 3h2a2 2 0 0 1 2 2v2"}],["path",{"d":"M21 17v2a2 2 0 0 1-2 2h-2"}],["path",{"d":"M7 21H5a2 2 0 0 1-2-2v-2"}],["path",{"d":"M8 14s1.5 2 4 2 4-2 4-2"}],["path",{"d":"M9 9h.01"}],["path",{"d":"M15 9h.01"}]],
    "search": [["circle",{"cx":"11","cy":"11","r":"8"}],["path",{"d":"m21 21-4.3-4.3"}]],
    "search-x": [["path",{"d":"m13.5 8.5-5 5"}],["path",{"d":"m8.5 8.5 5 5"}],["circle",{"cx":"11","cy":"11","r":"8"}],["path",{"d":"m21 21-4.3-4.3"}]],
    "settings": [["path",{"d":"M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"}],["circle",{"cx":"12","cy":"12","r":"3"}]],
    "shield-alert": [["path",{"d":"M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"}],["path",{"d":"M12 8v4"}],["path",{"d":"M12 16h.01"}]],
    "shield-check": [["path",{"d":"M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"}],["path",{"d":"m9 12 2 2 4-4"}]],
    "shopping-bag": [["path",{"d":"M6 2 3 6v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2V6l-3-4Z"}],["path",{"d":"M3 6h18"}],["path",{"d":"M16 10a4 4 0 0 1-8 0"}]],
    "skull": [["circle",{"cx":"9","cy":"12","r":"1"}],["circle",{"cx":"15","cy":"12","r":"1"}],["path",{"d":"M8 20v2h8v-2"}],["path",{"d":"m12.5 17-.5-1-.5 1h1z"}],["path",{"d":"M16 20a2 2 0 0 0 1.56-3.25 8 8 0 1 0-11.12 0A2 2 0 0 0 8 20"}]],
    "sliders-horizontal": [["line",{"x1":"21","x2":"14","y1":"4","y2":"4"}],["line",{"x1":"10","x2":"3","y1":"4","y2":"4"}],["line",{"x1":"21","x2":"12","y1":"12","y2":"12"}],["line",{"x1":"8","x2":"3","y1":"12","y2":"12"}],["line",{"x1":"21","x2":"16","y1":"20","y2":"20"}],["line",{"x1":"12","x2":"3","y1":"20","y2":"20"}],["line",{"x1":"14","x2":"14","y1":"2","y2":"6"}],["line",{"x1":"8","x2":"8","y1":"10","y2":"14"}],["line",{"x1":"16","x2":"16","y1":"18","y2":"22"}]],
    "swords": [["polyline",{"points":"14.5 17.5 3 6 3 3 6 3 17.5 14.5"}],["line",{"x1":"13","x2":"19","y1":"19","y2":"13"}],["line",{"x1":"16","x2":"20","y1":"16","y2":"20"}],["line",{"x1":"19","x2":"21","y1":"21","y2":"19"}],["polyline",{"points":"14.5 6.5 18 3 21 3 21 6 17.5 9.5"}],["line",{"x1":"5","x2":"9","y1":"14","y2":"18"}],["line",{"x1":"7","x2":"4","y1":"17","y2":"20"}],["line",{"x1":"3","x2":"5","y1":"19","y2":"21"}]],
    "table-2": [["path",{"d":"M9 3H5a2 2 0 0 0-2 2v4m6-6h10a2 2 0 0 1 2 2v4M9 3v18m0 0h10a2 2 0 0 0 2-2V9M9 21H5a2 2 0 0 1-2-2V9m0 0h18"}]],
    "timer": [["line",{"x1":"10","x2":"14","y1":"2","y2":"2"}],["line",{"x1":"12","x2":"15","y1":"14","y2":"11"}],["circle",{"cx":"12","cy":"14","r":"8"}]],
    "trash-2": [["path",{"d":"M3 6h18"}],["path",{"d":"M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"}],["path",{"d":"M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"}],["line",{"x1":"10","x2":"10","y1":"11","y2":"17"}],["line",{"x1":"14","x2":"14","y1":"11","y2":"17"}]],
    "user-round": [["circle",{"cx":"12","cy":"8","r":"5"}],["path",{"d":"M20 21a8 8 0 0 0-16 0"}]],
    "users": [["path",{"d":"M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"}],["circle",{"cx":"9","cy":"7","r":"4"}],["path",{"d":"M22 21v-2a4 4 0 0 0-3-3.87"}],["path",{"d":"M16 3.13a4 4 0 0 1 0 7.75"}]],
    "video": [["path",{"d":"m22 8-6 4 6 4V8Z"}],["rect",{"width":"14","height":"12","x":"2","y":"6","rx":"2","ry":"2"}]],
    "volume-1": [["polygon",{"points":"11 5 6 9 2 9 2 15 6 15 11 19 11 5"}],["path",{"d":"M15.54 8.46a5 5 0 0 1 0 7.07"}]],
    "volume-2": [["polygon",{"points":"11 5 6 9 2 9 2 15 6 15 11 19 11 5"}],["path",{"d":"M15.54 8.46a5 5 0 0 1 0 7.07"}],["path",{"d":"M19.07 4.93a10 10 0 0 1 0 14.14"}]],
    "x": [["path",{"d":"M18 6 6 18"}],["path",{"d":"m6 6 12 12"}]],
  };
  // </icons>

  const NUM = /[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/g;
  const ARGS = {M: 2, L: 2, H: 1, V: 1, C: 6, S: 4, Q: 4, T: 2, A: 7, Z: 0};

  // SVG path data as absolute canvas operations: ["M", x, y], ["L", x, y],
  // ["C", x1, y1, x2, y2, x, y], ["Q", x1, y1, x, y], ["E", cx, cy, rx, ry, rot, a0, a1, ccw]
  // (an arc, as ctx.ellipse takes it) and ["Z"]. Unknown commands end the path.
  function pathOps(d) {
    const out = [];
    const toks = [...String(d).matchAll(/([MmLlHhVvCcSsQqTtAaZz])([^MmLlHhVvCcSsQqTtAaZz]*)/g)];
    let x = 0, y = 0, sx = 0, sy = 0, lc = null, lq = null; // pen, subpath start, last control points
    for (const [, cmd, rest] of toks) {
      const up = cmd.toUpperCase(), rel = cmd !== up, n = ARGS[up];
      // Arc flags may be written without separators ("a1 1 0 001 1"): read them one digit each.
      const nums = up === "A" ? arcNums(rest) : (rest.match(NUM) || []).map(Number);
      if (up === "Z") { out.push(["Z"]); x = sx; y = sy; lc = lq = null; continue; }
      if (!n || nums.length < n) break;
      for (let i = 0; i + n <= nums.length; i += n) {
        const a = nums.slice(i, i + n);
        const ox = rel ? x : 0, oy = rel ? y : 0;
        let c = up === "M" && i > 0 ? "L" : up; // extra pairs after M are lines
        if (c === "M") { x = a[0] + ox; y = a[1] + oy; sx = x; sy = y; out.push(["M", x, y]); lc = lq = null; }
        else if (c === "L") { x = a[0] + ox; y = a[1] + oy; out.push(["L", x, y]); lc = lq = null; }
        else if (c === "H") { x = a[0] + (rel ? x : 0); out.push(["L", x, y]); lc = lq = null; }
        else if (c === "V") { y = a[0] + (rel ? y : 0); out.push(["L", x, y]); lc = lq = null; }
        else if (c === "C" || c === "S") {
          let x1, y1, k = 0;
          if (c === "C") { x1 = a[0] + ox; y1 = a[1] + oy; k = 2; } else { x1 = lc ? 2 * x - lc[0] : x; y1 = lc ? 2 * y - lc[1] : y; }
          const x2 = a[k] + ox, y2 = a[k + 1] + oy, ex = a[k + 2] + ox, ey = a[k + 3] + oy;
          out.push(["C", x1, y1, x2, y2, ex, ey]); lc = [x2, y2]; lq = null; x = ex; y = ey;
        } else if (c === "Q" || c === "T") {
          let x1, y1, k = 0;
          if (c === "Q") { x1 = a[0] + ox; y1 = a[1] + oy; k = 2; } else { x1 = lq ? 2 * x - lq[0] : x; y1 = lq ? 2 * y - lq[1] : y; }
          const ex = a[k] + ox, ey = a[k + 1] + oy;
          out.push(["Q", x1, y1, ex, ey]); lq = [x1, y1]; lc = null; x = ex; y = ey;
        } else if (c === "A") {
          const ex = a[5] + ox, ey = a[6] + oy;
          out.push(...arcOps(x, y, a[0], a[1], a[2], a[3], a[4], ex, ey)); lc = lq = null; x = ex; y = ey;
        }
      }
    }
    return out;
  }
  function arcNums(s) {
    const out = [];
    const re = /[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?/y;
    let i = 0, k = 0;
    while (i < s.length) {
      if (/[\s,]/.test(s[i])) { i++; continue; }
      const slot = k % 7;
      if (slot === 3 || slot === 4) { if (s[i] !== "0" && s[i] !== "1") break; out.push(Number(s[i])); i++; k++; continue; }
      re.lastIndex = i;
      const m = re.exec(s);
      if (!m) break;
      out.push(Number(m[0])); i = re.lastIndex; k++;
    }
    return out;
  }
  // An SVG arc (from x1,y1 to x2,y2) as ctx.ellipse's centre parameters (SVG 1.1, F.6.5).
  function arcOps(x1, y1, rx, ry, rotDeg, large, sweep, x2, y2) {
    if (x1 === x2 && y1 === y2) return [];
    rx = Math.abs(rx); ry = Math.abs(ry);
    if (!rx || !ry) return [["L", x2, y2]];
    const phi = rotDeg * Math.PI / 180, cos = Math.cos(phi), sin = Math.sin(phi);
    const dx = (x1 - x2) / 2, dy = (y1 - y2) / 2;
    const xp = cos * dx + sin * dy, yp = -sin * dx + cos * dy;
    const lam = (xp * xp) / (rx * rx) + (yp * yp) / (ry * ry);
    if (lam > 1) { const s = Math.sqrt(lam); rx *= s; ry *= s; }
    const num = rx * rx * ry * ry - rx * rx * yp * yp - ry * ry * xp * xp;
    const den = rx * rx * yp * yp + ry * ry * xp * xp;
    let co = Math.sqrt(Math.max(0, num / den));
    if (!!large === !!sweep) co = -co;
    const cxp = co * rx * yp / ry, cyp = -co * ry * xp / rx;
    const cx = cos * cxp - sin * cyp + (x1 + x2) / 2, cy = sin * cxp + cos * cyp + (y1 + y2) / 2;
    const ang = (ux, uy, vx, vy) => Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy);
    const a0 = ang(1, 0, (xp - cxp) / rx, (yp - cyp) / ry);
    let da = ang((xp - cxp) / rx, (yp - cyp) / ry, (-xp - cxp) / rx, (-yp - cyp) / ry);
    if (!sweep && da > 0) da -= 2 * Math.PI;
    if (sweep && da < 0) da += 2 * Math.PI;
    return [["E", cx, cy, rx, ry, phi, a0, a0 + da, !sweep]];
  }

  // One element as canvas operations (on the 24-unit grid).
  function elementOps([tag, a]) {
    const n = k => Number(a[k]) || 0;
    const pts = s => (String(s || "").match(NUM) || []).map(Number);
    if (tag === "path") return pathOps(a.d);
    if (tag === "line") return [["M", n("x1"), n("y1")], ["L", n("x2"), n("y2")]];
    if (tag === "circle") return [["M", n("cx") + n("r"), n("cy")], ["E", n("cx"), n("cy"), n("r"), n("r"), 0, 0, 2 * Math.PI, false], ["Z"]];
    if (tag === "ellipse") return [["M", n("cx") + n("rx"), n("cy")], ["E", n("cx"), n("cy"), n("rx"), n("ry"), 0, 0, 2 * Math.PI, false], ["Z"]];
    if (tag === "polyline" || tag === "polygon") {
      const p = pts(a.points), ops = [];
      for (let i = 0; i + 1 < p.length; i += 2) ops.push([i ? "L" : "M", p[i], p[i + 1]]);
      if (tag === "polygon") ops.push(["Z"]);
      return ops;
    }
    if (tag === "rect") {
      const x = n("x"), y = n("y"), w = n("width"), h = n("height");
      const r = Math.min(Number(a.rx != null ? a.rx : a.ry) || 0, w / 2, h / 2);
      if (!r) return [["M", x, y], ["L", x + w, y], ["L", x + w, y + h], ["L", x, y + h], ["Z"]];
      const P = Math.PI;
      return [["M", x + r, y], ["L", x + w - r, y], ["E", x + w - r, y + r, r, r, 0, -P / 2, 0, false],
        ["L", x + w, y + h - r], ["E", x + w - r, y + h - r, r, r, 0, 0, P / 2, false],
        ["L", x + r, y + h], ["E", x + r, y + h - r, r, r, 0, P / 2, P, false],
        ["L", x, y + r], ["E", x + r, y + r, r, r, 0, P, P * 1.5, false], ["Z"]];
    }
    return [];
  }

  const cache = new Map();
  // An icon's operations, one list per element (cached).
  function ops(name) {
    if (!cache.has(name)) cache.set(name, has(name) ? ICONS[name].map(elementOps) : []);
    return cache.get(name);
  }
  const has = name => Object.prototype.hasOwnProperty.call(ICONS, name);

  // Draw icon `name` on a 2D context, filling a size×size square at its origin, in `color`.
  // weight: the stroke width on the 24-unit grid (Lucide's is 2). Returns false for an unknown name.
  function draw(g, name, size, color, weight = 2) {
    if (!has(name)) return false;
    const k = size / 24;
    g.save();
    g.scale(k, k);
    g.strokeStyle = color; g.lineWidth = weight; g.lineCap = "round"; g.lineJoin = "round";
    for (const list of ops(name)) {
      g.beginPath();
      for (const o of list) {
        if (o[0] === "M") g.moveTo(o[1], o[2]);
        else if (o[0] === "L") g.lineTo(o[1], o[2]);
        else if (o[0] === "C") g.bezierCurveTo(o[1], o[2], o[3], o[4], o[5], o[6]);
        else if (o[0] === "Q") g.quadraticCurveTo(o[1], o[2], o[3], o[4]);
        else if (o[0] === "E") g.ellipse(o[1], o[2], o[3], o[4], o[5], o[6], o[7], o[8]);
        else if (o[0] === "Z") g.closePath();
      }
      g.stroke();
    }
    g.restore();
    return true;
  }

  return {has, draw, ops, pathOps, names: () => Object.keys(ICONS)};
})();
if (typeof module !== "undefined" && module.exports) module.exports = axidpsLucide;
