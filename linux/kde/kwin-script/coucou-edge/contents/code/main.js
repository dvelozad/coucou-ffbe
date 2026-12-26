// Coucou from a screen edge.
//
// System Settings > Screen Edges (and Touchscreen) lists "Coucou Dashboard"
// because of X-KWin-Border-Activate in metadata.json; the edges chosen there
// arrive as BorderActivate / TouchBorderActivate. Reaching one asks the daemon
// to reveal the dashboard (contract 1.11); the widget does the rest. No window
// sits on the edge, so nothing blocks clicks or KWin's own edges.

// KWin's ElectricBorder order.
const EDGES = ["top", "top-right", "right", "bottom-right", "bottom", "bottom-left", "left", "top-left"];

let pointerEdges = [];
let touchEdges = [];

function reveal(edge) {
    callDBus("org.coucou.Daemon", "/org/coucou/Daemon", "org.coucou.Daemon1", "Reveal", EDGES[edge] || "");
}

function chosen(key) {
    const edges = [];
    for (const item of readConfig(key, "").toString().split(",")) {
        const edge = parseInt(item, 10);
        if (isFinite(edge) && edge >= 0 && edge < EDGES.length)
            edges.push(edge);
    }
    return edges;
}

function init() {
    for (const edge of pointerEdges)
        unregisterScreenEdge(edge);
    for (const edge of touchEdges)
        unregisterTouchScreenEdge(edge);

    pointerEdges = chosen("BorderActivate");
    for (const edge of pointerEdges)
        registerScreenEdge(edge, function () { reveal(edge); });

    touchEdges = chosen("TouchBorderActivate");
    for (const edge of touchEdges)
        registerTouchScreenEdge(edge, function () { reveal(edge); });
}

options.configChanged.connect(init);
init();
