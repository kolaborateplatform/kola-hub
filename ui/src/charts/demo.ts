import {
  chartFigure,
  exportChartPng,
  exportChartSvg,
  renderChart,
  type ChartSpec,
} from "./index.js";

// Invented survey data for visual and edge-case verification only.
const SPECS: ChartSpec[] = [
  {
    kind: "bar",
    data: {
      categories: ["North Market", "East Market", "West Market", "South Market", "Central Yard"],
      series: [{ name: "Bags sold", values: [140, 95, 210, 125, 175] }],
    },
    options: {
      title: "Weekly maize sales by market",
      subtitle: "Single-series bar chart with direct labels",
      xLabel: "Market",
      yLabel: "Bags",
    },
  },
  {
    kind: "stackedBar",
    data: {
      categories: ["Jan", "Feb", "Mar", "Apr"],
      series: [
        { name: "Maize", values: [120, 150, 90, 180] },
        { name: "Beans", values: [80, 65, 110, 95] },
        { name: "Spoilage (loss)", values: [-25, -15, -40, -10] },
      ],
    },
    options: {
      title: "Monthly stock change with losses",
      subtitle: "Stacked bar chart with negative values",
      yLabel: "Kilograms",
    },
  },
  {
    kind: "line",
    data: {
      categories: ["Week 1", "Week 2", "Week 3", "Week 4", "Week 5", "Week 6"],
      series: [
        { name: "Maize price", values: [1800, 1950, Number.NaN, 2100, 2050, 2200] },
        { name: "Beans price", values: [3200, 3100, 3300, Number.POSITIVE_INFINITY, 3150, 3400] },
        { name: "Millet price", values: [2400, 2450, 2500, 2600, 2550, 2700] },
      ],
    },
    options: {
      title: "Price trend with missing readings",
      subtitle: "Line chart handling NaN and Infinity gaps",
      yLabel: "UGX per kg",
    },
  },
  {
    kind: "area",
    data: {
      categories: ["Q1", "Q2", "Q3", "Q4"],
      series: [
        { name: "North hub", values: [420, 510, 480, 610] },
        { name: "South hub", values: [260, 310, 290, 390] },
      ],
    },
    options: {
      title: "Quarterly deliveries",
      subtitle: "Area chart with pattern fills and dashed strokes",
      yLabel: "Orders",
    },
  },
  {
    kind: "pie",
    data: {
      slices: [
        { label: "Maize flour", value: 420 },
        { label: "Dry beans", value: 260 },
        { label: "Groundnuts", value: 180 },
        { label: "Sorghum", value: 95 },
        { label: "Cassava chips", value: 45 },
      ],
    },
    options: {
      title: "Share of basket by crop",
      subtitle: "Pie chart with patterns, percentages and legend",
    },
  },
  {
    kind: "donut",
    data: {
      slices: Array.from({ length: 500 }, (_, i) => ({
        label: `Market stall number ${i + 1} with a very long descriptive name`,
        value: i < 5 ? (5 - i) * 120 : 2,
      })),
    },
    options: {
      title: "500 categories grouped into Other",
      subtitle: "Donut chart with long labels and 500 slices",
    },
  },
  {
    kind: "scatter",
    data: {
      series: [
        {
          name: "Dry season",
          points: [
            { x: -10, y: 12, label: "Site A" },
            { x: 5, y: 24, label: "Site B" },
            { x: 18, y: 31, label: "Site C" },
            { x: Number.NaN, y: 50, label: "Bad X" },
          ],
        },
        {
          name: "Wet season",
          points: [
            { x: -4, y: -8, label: "Site D" },
            { x: 12, y: 15, label: "Site E" },
            { x: 25, y: 42, label: "Site F" },
          ],
        },
      ],
    },
    options: {
      title: "Yield change vs rainfall offset",
      subtitle: "Scatter plot with negative axes and non-finite point skipped",
      xLabel: "Rainfall delta (mm)",
      yLabel: "Yield change (%)",
    },
  },
  {
    kind: "bar",
    data: {
      categories: Array.from({ length: 500 }, (_, i) => `Category ${i + 1}`),
      series: [
        {
          name: "Daily count",
          values: Array.from({ length: 500 }, (_, i) => Math.round(50 + 35 * Math.sin(i / 18))),
        },
      ],
    },
    options: {
      title: "500 categories stress test",
      subtitle: "Thinned x-axis ticks and dense bars",
    },
  },
  {
    kind: "bar",
    data: {
      categories: ["An exceptionally long category label that would overflow without truncation"],
      series: [{ name: "Single reading", values: [42] }],
    },
    options: {
      title: "One point with a very long label",
    },
  },
  {
    kind: "line",
    data: {
      categories: [],
      series: [],
    },
    options: {
      title: "Empty data handling",
      subtitle: "Clean fallback with accessible title and table",
    },
  },
];

const root = document.getElementById("demo-root");
const status = document.getElementById("demo-status");

if (root && status) {
  for (const spec of SPECS) {
    const card = document.createElement("section");
    card.className = "demo-card";

    const svg = renderChart(spec);
    const fig = chartFigure(svg, spec);
    card.appendChild(fig);

    const actions = document.createElement("div");
    actions.className = "demo-actions";

    const svgBtn = document.createElement("button");
    svgBtn.type = "button";
    svgBtn.className = "demo-btn";
    svgBtn.textContent = "Export SVG";
    svgBtn.addEventListener("click", () => {
      const xml = exportChartSvg(svg);
      status.textContent = `Exported SVG (${xml.length} bytes) for "${spec.options.title}"`;
    });

    const pngBtn = document.createElement("button");
    pngBtn.type = "button";
    pngBtn.className = "demo-btn";
    pngBtn.textContent = "Export PNG";
    pngBtn.addEventListener("click", () => {
      void exportChartPng(svg).then(
        (blob) => {
          status.textContent = `Exported PNG (${blob.size} bytes, ${blob.type}) for "${spec.options.title}"`;
        },
        (err: unknown) => {
          status.textContent = `PNG export failed: ${String(err)}`;
        },
      );
    });

    actions.appendChild(svgBtn);
    actions.appendChild(pngBtn);
    card.appendChild(actions);
    root.appendChild(card);
  }
  status.textContent = `Rendered ${SPECS.length} charts.`;
}
