import * as React from "react";
import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { ThemeProvider } from "@atrium/ui";

import { BriefEnvironmentDataModel } from "../src/modules/brief/BriefEnvironmentDataModel";
import { createBriefI18n } from "../src/modules/brief/catalog";
import {
  ER_ENTITY_WIDTH,
  ER_HEADER_HEIGHT,
  erCardinalityMarks,
  filterErEntities,
  layoutErGraph,
} from "../src/modules/brief/er";
import type {
  BriefWorkspaceCardinality,
  BriefWorkspaceView,
} from "../src/modules/brief/types";

const t = createBriefI18n("en").t;

function makeErWorkspace(): BriefWorkspaceView {
  return {
    schema_version: 2,
    overview: { summary: "Keep this overview" },
    data_models: [
      {
        id: "model-er",
        title: "Core ER model",
        description: "Entities and relations",
        entities: [
          {
            id: "customer",
            name: "Customer",
            columns: [
              {
                id: "customer-id",
                name: "id",
                data_type: "uuid",
                primary_key: true,
                nullable: false,
              },
              {
                id: "customer-email",
                name: "email",
                data_type: "text",
                nullable: false,
                unique: true,
              },
              {
                id: "customer-note",
                name: "note",
                data_type: "text",
                nullable: true,
              },
            ],
          },
          {
            id: "order",
            name: "Order",
            columns: [
              {
                id: "order-id",
                name: "id",
                data_type: "uuid",
                primary_key: true,
                nullable: false,
              },
              {
                id: "order-customer",
                name: "customer_id",
                data_type: "uuid",
                nullable: false,
              },
              {
                id: "order-total",
                name: "total",
                data_type: "numeric",
                nullable: false,
              },
            ],
          },
          {
            id: "tag",
            name: "Tag",
            columns: [
              {
                id: "tag-id",
                name: "id",
                data_type: "uuid",
                primary_key: true,
                nullable: false,
              },
              { id: "tag-label", name: "label", data_type: "text", nullable: false },
            ],
          },
          {
            id: "profile",
            name: "Profile",
            columns: [
              {
                id: "profile-id",
                name: "id",
                data_type: "uuid",
                primary_key: true,
                nullable: false,
              },
              { id: "profile-bio", name: "bio", data_type: "text", nullable: true },
            ],
          },
        ],
        relations: [
          {
            id: "rel-order-customer",
            from_entity: "order",
            from_columns: ["customer_id"],
            to_entity: "customer",
            to_columns: ["id"],
            cardinality: "many_to_one" as unknown as BriefWorkspaceCardinality,
            label: "placed by",
          },
          {
            id: "rel-order-tags",
            from_entity: "order",
            to_entity: "tag",
            cardinality: "many_to_many",
            label: "tagged",
          },
          {
            id: "rel-customer-profile",
            from_entity: "customer",
            to_entity: "profile",
            cardinality: "one_to_one",
            label: "has",
          },
          {
            id: "rel-customer-tags",
            from_entity: "customer",
            to_entity: "tag",
            cardinality: "one_to_many",
            label: "favorite",
          },
        ],
      },
    ],
  };
}

function Harness({
  initial,
  disabled,
  onChange,
}: {
  initial: BriefWorkspaceView;
  disabled?: boolean;
  onChange?: (next: BriefWorkspaceView) => void;
}) {
  const [workspace, setWorkspace] = React.useState(initial);
  return (
    <ThemeProvider defaultTheme="atrium-dark">
      <BriefEnvironmentDataModel
        workspace={workspace}
        t={t}
        disabled={disabled}
        onChange={(next) => {
          setWorkspace(next);
          onChange?.(next);
        }}
      />
    </ThemeProvider>
  );
}

function renderWorkspace(initial: BriefWorkspaceView = makeErWorkspace(), disabled?: boolean) {
  const onChange = vi.fn<(next: BriefWorkspaceView) => void>();
  render(<Harness initial={initial} disabled={disabled} onChange={onChange} />);
  return { onChange };
}

function nodeFor(entityId: string): HTMLElement {
  const node = document.querySelector(`[data-er-entity-id="${entityId}"]`);
  if (!node) throw new Error(`Missing ER entity node ${entityId}`);
  return node as HTMLElement;
}

function edgeFor(relationId: string): HTMLElement {
  const edge = document.querySelector(`[data-er-relation-id="${relationId}"]`);
  if (!edge) throw new Error(`Missing ER relation edge ${relationId}`);
  return edge as HTMLElement;
}

function latestWorkspace(onChange: ReturnType<typeof vi.fn>): BriefWorkspaceView {
  const calls = onChange.mock.calls as Array<[BriefWorkspaceView]>;
  const last = calls[calls.length - 1];
  if (!last) throw new Error("onChange was not called");
  return last[0];
}

describe("P10 Brief ER helpers", () => {
  it("computes deterministic dagre layout with explicit sizes and cardinality marks", () => {
    const workspace = makeErWorkspace();
    const model = workspace.data_models?.[0];
    expect(model).toBeDefined();
    const entities = (model?.entities ?? []).map((entity) => ({
      id: entity.id,
      columns: entity.columns,
    }));
    const relations = model?.relations ?? [];

    const first = layoutErGraph(entities, relations, new Set());
    const second = layoutErGraph(entities, relations, new Set());
    expect([...first.nodes.entries()]).toEqual([...second.nodes.entries()]);
    expect(first.width).toBeGreaterThan(0);
    expect(first.height).toBeGreaterThan(0);
    for (const node of first.nodes.values()) {
      expect(node.width).toBe(ER_ENTITY_WIDTH);
      expect(Number.isFinite(node.x)).toBe(true);
      expect(Number.isFinite(node.y)).toBe(true);
      expect(node.height).toBeGreaterThanOrEqual(ER_HEADER_HEIGHT);
    }
    expect(first.nodes.get("order")?.height).toBeGreaterThan(ER_HEADER_HEIGHT);

    const collapsed = layoutErGraph(entities, relations, new Set(["order"]));
    expect(collapsed.nodes.get("order")?.height).toBe(ER_HEADER_HEIGHT);
    expect(collapsed.nodes.get("order")?.y).not.toBe(first.nodes.get("order")?.y);

    expect(erCardinalityMarks("one_to_one")).toEqual({ source: "1", target: "1" });
    expect(erCardinalityMarks("one_to_many")).toEqual({ source: "1", target: "N" });
    expect(erCardinalityMarks("many_to_many")).toEqual({ source: "N", target: "M" });
    expect(erCardinalityMarks("many_to_one")).toEqual({ source: "N", target: "1" });
    expect(erCardinalityMarks(undefined)).toEqual({ source: "1", target: "N" });

    const filtered = filterErEntities(model?.entities ?? [], "email");
    expect(filtered.map((entry) => entry.entity.id)).toEqual(["customer"]);
    expect(filtered[0]?.columns.map((column) => column.id)).toEqual(["customer-email"]);
    expect(filterErEntities(model?.entities ?? [], "zzzz")).toEqual([]);
  });
});

describe("P10 Brief ER React Flow canvas", () => {
  it("renders custom entity nodes, PK/FK/unique/nullable markers and cardinality edges", async () => {
    renderWorkspace();
    const canvas = document.querySelector('[data-brief-er-canvas="true"]') as HTMLElement;
    expect(canvas).not.toBeNull();
    expect(document.querySelector('[data-brief-er="true"]')).not.toBeNull();

    const customer = nodeFor("customer");
    expect(customer).toHaveTextContent("Customer");
    expect(customer).toHaveTextContent("id");
    expect(customer).toHaveTextContent("email");
    expect(customer).toHaveTextContent("text");
    expect(customer).toHaveTextContent("3 columns");
    expect(customer).toHaveTextContent("3 relations");
    expect(customer).toHaveAttribute("data-brief-entity-id", "customer");

    const customerId = customer.querySelector(
      '[data-brief-er-column-id="customer-id"]',
    ) as HTMLElement;
    expect(customerId).toHaveAttribute("data-column-pk", "true");
    expect(customerId).toHaveAttribute("data-column-fk", "false");
    expect(customerId).toHaveTextContent("PK");

    const customerEmail = customer.querySelector(
      '[data-er-column-id="customer-email"]',
    ) as HTMLElement;
    expect(customerEmail).toHaveAttribute("data-column-unique", "true");
    expect(customerEmail).toHaveTextContent("Unique");

    const customerNote = customer.querySelector(
      '[data-er-column-id="customer-note"]',
    ) as HTMLElement;
    expect(customerNote).toHaveAttribute("data-column-nullable", "true");
    expect(customerNote).toHaveTextContent("NULL");

    const order = nodeFor("order");
    expect(order).toHaveTextContent("Order");
    expect(order).toHaveTextContent("customer_id");
    const orderCustomer = order.querySelector(
      '[data-er-column-id="order-customer"]',
    ) as HTMLElement;
    expect(orderCustomer).toHaveAttribute("data-column-pk", "false");
    expect(orderCustomer).toHaveAttribute("data-column-fk", "true");
    expect(orderCustomer).toHaveTextContent("FK");

    const flowNode = customer.closest(".react-flow__node") as HTMLElement | null;
    expect(flowNode).not.toBeNull();
    expect(flowNode?.style.width).toBe(`${ER_ENTITY_WIDTH}px`);

    await waitFor(() => expect(edgeFor("rel-order-customer")).toBeTruthy());
    const manyToOne = edgeFor("rel-order-customer");
    expect(manyToOne).toHaveAttribute("data-er-cardinality", "many_to_one");
    expect(manyToOne).toHaveTextContent("N : 1");
    expect(manyToOne).toHaveTextContent("placed by");
    expect(manyToOne).toHaveAttribute("data-er-source-mark", "N");
    expect(manyToOne).toHaveAttribute("data-er-target-mark", "1");

    const manyToMany = edgeFor("rel-order-tags");
    expect(manyToMany).toHaveAttribute("data-er-cardinality", "many_to_many");
    expect(manyToMany).toHaveTextContent("N : M");
    expect(manyToMany).toHaveTextContent("tagged");

    const oneToOne = edgeFor("rel-customer-profile");
    expect(oneToOne).toHaveAttribute("data-er-cardinality", "one_to_one");
    expect(oneToOne).toHaveTextContent("1 : 1");
    expect(oneToOne).toHaveTextContent("has");

    const oneToMany = edgeFor("rel-customer-tags");
    expect(oneToMany).toHaveAttribute("data-er-cardinality", "one_to_many");
    expect(oneToMany).toHaveTextContent("1 : N");
    expect(oneToMany).toHaveTextContent("favorite");

    // Relation editing panel keeps the legacy selectors and labels.
    const relationRow = document.querySelector(
      '[data-brief-relation-row="rel-order-customer"]',
    ) as HTMLElement;
    expect(relationRow).toHaveTextContent("N : 1");
    expect(relationRow).toHaveTextContent("Order → Customer");
    expect(document.querySelector('[data-brief-relation-id="rel-order-customer"]')).toHaveTextContent(
      "N : 1",
    );
    expect(screen.getByPlaceholderText("Search entities or columns…")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Fit view" })).toBeInTheDocument();
    expect(document.querySelector('[data-brief-er-view-toggle="visual"]')).toHaveAttribute(
      "aria-pressed",
      "true",
    );
    expect(screen.getByText(/Drag to pan, scroll to zoom/)).toBeInTheDocument();
  });

  it("selects entities, columns and relations from the canvas and updates the inspector", async () => {
    const user = userEvent.setup();
    renderWorkspace();

    const order = nodeFor("order");
    await user.click(within(order).getByText("Order"));
    await waitFor(() =>
      expect(document.querySelector('[data-brief-entity-form="order"]')).not.toBeNull(),
    );
    expect(screen.getByLabelText("Entity name")).toHaveValue("Order");
    expect(nodeFor("order")).toHaveAttribute("data-entity-selected", "true");

    const orderCustomer = nodeFor("order").querySelector(
      '[data-er-column-id="order-customer"]',
    ) as HTMLElement;
    await user.click(orderCustomer);
    await waitFor(() =>
      expect(
        document.querySelector('[data-brief-column-row="order-customer"]'),
      ).toHaveAttribute("data-brief-column-selected", "true"),
    );
    expect(nodeFor("order").querySelector('[data-er-column-id="order-customer"]')).toHaveAttribute(
      "data-er-column-selected",
      "true",
    );
    expect(document.querySelector('[data-brief-entity-form="order"]')).not.toBeNull();

    const edge = edgeFor("rel-order-tags");
    await user.click(edge);
    await waitFor(() =>
      expect(
        document.querySelector('[data-brief-selected-relation="rel-order-tags"]'),
      ).not.toBeNull(),
    );
    const summary = document.querySelector(
      '[data-brief-selected-relation="rel-order-tags"]',
    ) as HTMLElement;
    expect(summary).toHaveTextContent("N : M (many to many)");
    expect(summary).toHaveTextContent("Order → Tag");
    expect(summary).toHaveTextContent("tagged");
    expect(
      document.querySelector('[data-brief-relation-row="rel-order-tags"]'),
    ).toHaveAttribute("data-relation-selected", "true");
  });

  it("collapses and expands entities with re-layout and bulk controls", async () => {
    renderWorkspace();

    const orderNode = nodeFor("order");
    expect(orderNode).toHaveAttribute("data-er-collapsed", "false");
    expect(orderNode).toHaveTextContent("total");
    const expandedHeight = parseFloat(
      (orderNode.closest(".react-flow__node") as HTMLElement).style.height,
    );
    expect(expandedHeight).toBeGreaterThan(ER_HEADER_HEIGHT);

    const toggle = orderNode.querySelector(
      '[data-er-collapse-toggle="order"]',
    ) as HTMLElement;
    fireEvent.click(toggle);
    await waitFor(() => expect(nodeFor("order")).toHaveAttribute("data-er-collapsed", "true"));
    const collapsedNode = nodeFor("order");
    expect(collapsedNode).not.toHaveTextContent("total");
    expect(collapsedNode).toHaveTextContent("3 columns");
    expect(collapsedNode).toHaveTextContent("2 relations");
    expect(collapsedNode.querySelector('[data-er-collapse-toggle="order"]')).toHaveAttribute(
      "aria-expanded",
      "false",
    );
    await waitFor(() => {
      const height = parseFloat(
        (collapsedNode.closest(".react-flow__node") as HTMLElement).style.height,
      );
      expect(height).toBe(ER_HEADER_HEIGHT);
    });

    fireEvent.click(
      collapsedNode.querySelector('[data-er-collapse-toggle="order"]') as HTMLElement,
    );
    await waitFor(() => expect(nodeFor("order")).toHaveAttribute("data-er-collapsed", "false"));
    expect(nodeFor("order")).toHaveTextContent("total");

    fireEvent.click(document.querySelector('[data-er-collapse-all="true"]') as HTMLElement);
    await waitFor(() => {
      for (const id of ["customer", "order", "tag", "profile"]) {
        expect(nodeFor(id)).toHaveAttribute("data-er-collapsed", "true");
      }
    });
    fireEvent.click(document.querySelector('[data-er-expand-all="true"]') as HTMLElement);
    await waitFor(() => expect(nodeFor("customer")).toHaveAttribute("data-er-collapsed", "false"));
  });

  it("filters entities and columns by search and shows an empty state for no matches", async () => {
    const user = userEvent.setup();
    renderWorkspace();
    const search = screen.getByPlaceholderText("Search entities or columns…");

    await user.type(search, "email");
    await waitFor(() => expect(document.querySelector('[data-er-entity-id="order"]')).toBeNull());
    expect(document.querySelector('[data-er-entity-id="customer"]')).not.toBeNull();
    expect(nodeFor("customer")).toHaveTextContent("email");
    expect(document.querySelector('[data-er-column-id="customer-email"]')).not.toBeNull();
    expect(document.querySelector('[data-er-column-id="customer-id"]')).toBeNull();
    expect(document.querySelector('[data-er-relation-id="rel-order-customer"]')).toBeNull();

    await user.clear(search);
    await user.type(search, "Order");
    await waitFor(() => expect(document.querySelector('[data-er-entity-id="order"]')).not.toBeNull());
    expect(document.querySelector('[data-er-entity-id="customer"]')).toBeNull();
    expect(nodeFor("order")).toHaveTextContent("customer_id");

    await user.clear(search);
    await user.type(search, "zzzz");
    await waitFor(() =>
      expect(document.querySelector('[data-er-empty="true"]')).toHaveTextContent(
        "No entity matches the search.",
      ),
    );
    expect(document.querySelector('[data-er-entity-id]')).toBeNull();

    await user.clear(search);
    await waitFor(() => expect(nodeFor("customer")).toBeTruthy());
    expect(nodeFor("order")).toBeTruthy();
    expect(edgeFor("rel-order-customer")).toBeTruthy();
  });

  it("edits columns and relations through the inspector and persists via onChange", async () => {
    const user = userEvent.setup();
    const { onChange } = renderWorkspace();

    const order = nodeFor("order");
    fireEvent.click(within(order).getByText("Order"));
    await waitFor(() =>
      expect(document.querySelector('[data-brief-entity-form="order"]')).not.toBeNull(),
    );

    const nameInput = screen.getByLabelText("Column name order-total");
    await user.clear(nameInput);
    await user.type(nameInput, "amount");
    const typeInput = screen.getByLabelText("Data type order-total");
    await user.clear(typeInput);
    await user.type(typeInput, "numeric(12,2)");
    await user.click(screen.getByLabelText("Unique order-total"));

    const afterColumnEdit = latestWorkspace(onChange);
    expect(afterColumnEdit.overview?.summary).toBe("Keep this overview");
    const editedModel = afterColumnEdit.data_models?.[0];
    const editedOrder = editedModel?.entities?.find((entity) => entity.id === "order");
    expect(editedOrder?.columns?.find((column) => column.id === "order-total")).toMatchObject({
      name: "amount",
      data_type: "numeric(12,2)",
      unique: true,
    });
    expect(nodeFor("order")).toHaveTextContent("amount");
    expect(nodeFor("order")).toHaveTextContent("numeric(12,2)");

    const cardinality = screen.getByLabelText("Cardinality rel-order-customer") as HTMLSelectElement;
    expect(within(cardinality).getByRole("option", { name: "N : 1" })).toBeInTheDocument();
    await user.selectOptions(cardinality, "one_to_many");
    const labelInput = screen.getByLabelText("Relation label rel-order-customer");
    await user.clear(labelInput);
    await user.type(labelInput, "belongs to");

    const afterRelationEdit = latestWorkspace(onChange);
    const editedRelation = afterRelationEdit.data_models?.[0]?.relations?.find(
      (relation) => relation.id === "rel-order-customer",
    );
    expect(editedRelation).toMatchObject({
      id: "rel-order-customer",
      cardinality: "one_to_many",
      label: "belongs to",
    });
    expect(editedRelation?.from_columns).toEqual(["customer_id"]);
    expect(editedRelation?.to_columns).toEqual(["id"]);
    await waitFor(() => {
      const edge = edgeFor("rel-order-customer");
      expect(edge).toHaveAttribute("data-er-cardinality", "one_to_many");
      expect(edge).toHaveTextContent("1 : N");
      expect(edge).toHaveTextContent("belongs to");
    });
  });

  it("updates relation column references when a referenced column is renamed", async () => {
    const user = userEvent.setup();
    const { onChange } = renderWorkspace();

    const order = nodeFor("order");
    fireEvent.click(within(order).getByText("Order"));
    await waitFor(() =>
      expect(document.querySelector('[data-brief-entity-form="order"]')).not.toBeNull(),
    );
    expect(nodeFor("order").querySelector('[data-er-column-id="order-customer"]')).toHaveAttribute(
      "data-column-fk",
      "true",
    );

    const input = screen.getByLabelText("Column name order-customer");
    await user.clear(input);
    await user.type(input, "buyer_id");

    // Intermediate empty values are fine, final value must propagate into relation refs.
    await waitFor(() => {
      const updated = latestWorkspace(onChange);
      const relation = updated.data_models?.[0]?.relations?.find(
        (candidate) => candidate.id === "rel-order-customer",
      );
      expect(relation?.from_columns).toEqual(["buyer_id"]);
    });
    expect(nodeFor("order")).toHaveTextContent("buyer_id");
    expect(nodeFor("order").querySelector('[data-er-column-id="order-customer"]')).toHaveAttribute(
      "data-column-fk",
      "true",
    );
  });

  it("keeps table editing reachable through the Graph/Table toggle", async () => {
    const user = userEvent.setup();
    const { onChange } = renderWorkspace();

    await user.click(screen.getByRole("button", { name: "Table" }));
    const table = document.querySelector('[data-brief-er-table="true"]') as HTMLElement;
    expect(table).not.toBeNull();
    expect(within(table).getByText("email")).toBeInTheDocument();
    expect(within(table).getAllByText("text").length).toBeGreaterThan(0);
    expect(within(table).getByText("customer_id")).toBeInTheDocument();
    expect(document.querySelector('[data-brief-er="true"]')).toBeNull();

    const columnRow = table.querySelector(
      '[data-brief-table-column="order-total"]',
    ) as HTMLElement;
    await user.click(columnRow);
    await waitFor(() =>
      expect(document.querySelector('[data-brief-entity-form="order"]')).not.toBeNull(),
    );
    expect(document.querySelector('[data-brief-table-column="order-total"]')).toHaveAttribute(
      "data-column-selected",
      "true",
    );
    expect(document.querySelector('[data-brief-column-row="order-total"]')).toHaveAttribute(
      "data-brief-column-selected",
      "true",
    );

    const nameInput = screen.getByLabelText("Column name order-total");
    await user.clear(nameInput);
    await user.type(nameInput, "grand_total");
    const afterEdit = latestWorkspace(onChange);
    expect(
      afterEdit.data_models?.[0]?.entities
        ?.find((entity) => entity.id === "order")
        ?.columns?.find((column) => column.id === "order-total")?.name,
    ).toBe("grand_total");
    expect(within(table).getByText("grand_total")).toBeInTheDocument();

    // Relation editing stays reachable while the table view is shown.
    const relationRow = document.querySelector(
      '[data-brief-relation-row="rel-order-tags"]',
    ) as HTMLElement;
    fireEvent.change(
      within(relationRow).getByLabelText("Cardinality rel-order-tags"),
      { target: { value: "many_to_one" } },
    );
    expect(latestWorkspace(onChange)).toBeTruthy();
    expect(
      document.querySelector('[data-brief-relation-row="rel-order-tags"]'),
    ).toHaveAttribute("data-relation-cardinality", "many_to_one");

    await user.click(screen.getByRole("button", { name: "Visual" }));
    await waitFor(() => expect(document.querySelector('[data-brief-er="true"]')).not.toBeNull());
    expect(nodeFor("order")).toHaveTextContent("grand_total");
    expect(edgeFor("rel-order-tags")).toHaveAttribute("data-er-cardinality", "many_to_one");
  });

  it("handles an empty workspace by creating a model and first entity without losing fields", async () => {
    const user = userEvent.setup();
    const { onChange } = renderWorkspace({
      schema_version: 1,
      overview: { summary: "Preserve me" },
    });

    expect(screen.getByText("No data models yet.")).toBeInTheDocument();
    const emptyPanel = document.querySelector('[data-brief-data-model-empty="true"]') as HTMLElement;
    expect(emptyPanel).not.toBeNull();

    await user.click(screen.getByRole("button", { name: "Add entity" }));
    expect(onChange).toHaveBeenCalledTimes(1);
    const next = latestWorkspace(onChange);
    expect(next.overview?.summary).toBe("Preserve me");
    expect(next.data_models).toHaveLength(1);
    expect(next.data_models?.[0]).toMatchObject({
      id: "model-1",
      title: "Data model",
    });
    expect(next.data_models?.[0]?.entities).toHaveLength(1);
    expect(next.data_models?.[0]?.entities?.[0]).toMatchObject({
      id: "entity-1",
      name: "New entity",
      columns: [
        expect.objectContaining({
          id: "column-1",
          name: "id",
          data_type: "uuid",
          primary_key: true,
        }),
      ],
    });
    await waitFor(() => expect(nodeFor("entity-1")).toHaveTextContent("New entity"));
    expect(document.querySelector('[data-brief-er="true"]')).not.toBeNull();
    expect(screen.getByRole("button", { name: "Add entity" })).toBeInTheDocument();
  });

  it("disables editing controls in read-only mode while keeping selection and filter usable", async () => {
    renderWorkspace(makeErWorkspace(), true);
    const search = screen.getByPlaceholderText("Search entities or columns…");
    expect(search).not.toBeDisabled();
    fireEvent.change(search, { target: { value: "customer" } });
    await waitFor(() => expect(document.querySelector('[data-brief-er="true"]')).not.toBeNull());
    expect(screen.getByLabelText("Entity name")).toBeDisabled();
    expect(screen.getByRole("button", { name: "Add entity" })).toBeDisabled();
    expect(document.querySelector('[data-brief-add-relation="true"]')).toBeDisabled();
    fireEvent.click(within(nodeFor("order")).getByText("Order"));
    await waitFor(() =>
      expect(document.querySelector('[data-brief-entity-form="order"]')).not.toBeNull(),
    );
    expect(screen.getByLabelText("Entity name")).toHaveValue("Order");
  });
});
