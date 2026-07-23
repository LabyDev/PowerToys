import { useCallback, useMemo, useRef, useState } from "react";
import { Group, Text, Badge, Tooltip, TextInput } from "@mantine/core";
import {
  CaretRightIcon,
  CaretDownIcon,
  MinusIcon,
} from "@phosphor-icons/react";
import { useTranslation } from "react-i18next";
import { useVirtualizer, VirtualItem } from "@tanstack/react-virtual";
import { SortTreeNode, SortOperation } from "../../types/filesorter";
import FileSorterItemActions from "./fileSorterItemActions";
import {
  renameTargetFolder,
  setForcedTarget,
} from "../../core/api/fileSorterApi";

const ROW_HEIGHT = 30;

interface SortPreviewTreeProps {
  root: SortTreeNode;
  plannedMovesBySource: Map<string, SortOperation[]>;
  excludedPaths: Set<string>;
  forcedTargets: Map<string, string>;
  replanPreview: () => Promise<void>;
  searchQuery?: string;
}

interface FlatRow {
  id: string; // path of the node before single-child-chain flattening
  displayNode: SortTreeNode;
  depth: number;
  nameChain: string[];
  plannedMoves: number;
  hasChildren: boolean;
  expandable: boolean;
  isExpanded: boolean;
}

// The path used to key a file for drag/drop and selection purposes: planned
// (already-routed) leaf nodes display a synthetic destinationFolder/fileName
// path, so their real identity is the operation's original source path.
const getSourceKey = (node: SortTreeNode) =>
  node.operation?.sourcePath ?? node.path;

const sortChildren = (children: SortTreeNode[]) =>
  [...children].sort((a, b) => {
    if (a.isDir && !b.isDir) return -1;
    if (!a.isDir && b.isDir) return 1;
    return a.name.localeCompare(b.name);
  });

interface NodeStats {
  matchesSearch: boolean;
  plannedMoves: number;
}

// Computes search-match and planned-move counts for every node in the tree.
// Depends only on tree shape and the search query, not on expand/collapse
// state, so it doesn't need to rerun on every toggle click.
function computeNodeStats(
  root: SortTreeNode,
  searchQuery: string,
): Map<SortTreeNode, NodeStats> {
  const stats = new Map<SortTreeNode, NodeStats>();

  const visit = (n: SortTreeNode): NodeStats => {
    const cached = stats.get(n);
    if (cached) return cached;

    let plannedMoves: number;
    if (!n.isDir) {
      plannedMoves = n.operation ? 1 : 0;
    } else if (!n.children) {
      plannedMoves = 0;
    } else {
      plannedMoves = n.children.reduce(
        (sum, c) => sum + visit(c).plannedMoves,
        0,
      );
    }

    let matchesSearch = n.name.toLowerCase().includes(searchQuery);
    if (!matchesSearch && n.children) {
      matchesSearch = n.children.some((c) => visit(c).matchesSearch);
    }

    const result = { matchesSearch, plannedMoves };
    stats.set(n, result);
    return result;
  };

  visit(root);
  return stats;
}

// Flattens the tree into the list of currently-visible rows, respecting
// expand/collapse state and the search filter, so rendering cost is
// proportional to visible rows rather than total subtree size. Reads
// precomputed stats instead of recursing over the whole tree.
function buildFlatRows(
  root: SortTreeNode,
  expandedMap: Record<string, boolean>,
  searchQuery: string,
  stats: Map<SortTreeNode, NodeStats>,
): FlatRow[] {
  const rows: FlatRow[] = [];

  const visit = (node: SortTreeNode, depth: number) => {
    if (searchQuery && !stats.get(node)!.matchesSearch) return;

    // Flatten single-child directory chains for display (e.g. "a/b/c")
    let displayNode = node;
    const nameChain = [displayNode.name];
    while (
      displayNode.isDir &&
      displayNode.children?.length === 1 &&
      displayNode.children[0].isDir
    ) {
      displayNode = displayNode.children[0];
      nameChain.push(displayNode.name);
    }

    const plannedMoves = stats.get(displayNode)!.plannedMoves;
    const hasChildren = displayNode.isDir && !!displayNode.children?.length;
    const expandable =
      (hasChildren || plannedMoves > 0) && !displayNode.operation;
    const defaultExpanded = hasChildren && plannedMoves > 0;
    const isExpanded = expandedMap[node.path] ?? defaultExpanded;

    rows.push({
      id: node.path,
      displayNode,
      depth,
      nameChain,
      plannedMoves,
      hasChildren,
      expandable,
      isExpanded,
    });

    if (expandable && isExpanded && hasChildren) {
      for (const child of sortChildren(displayNode.children!)) {
        visit(child, depth + 1);
      }
    }
  };

  visit(root, 0);
  return rows;
}

const SortPreviewTree = ({
  root,
  plannedMovesBySource,
  excludedPaths,
  forcedTargets,
  replanPreview,
  searchQuery = "",
}: SortPreviewTreeProps) => {
  const { t } = useTranslation();
  const parentRef = useRef<HTMLDivElement>(null);
  const [expandedMap, setExpandedMap] = useState<Record<string, boolean>>({});
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingValue, setEditingValue] = useState("");
  const [dragOverId, setDragOverId] = useState<string | null>(null);
  const dragEnterCounts = useRef<Map<string, number>>(new Map());
  const [selectedPaths, setSelectedPaths] = useState<Set<string>>(new Set());
  const [lastClickedIndex, setLastClickedIndex] = useState<number | null>(null);

  const normalizedQuery = searchQuery.toLowerCase();

  const nodeStats = useMemo(
    () => computeNodeStats(root, normalizedQuery),
    [root, normalizedQuery],
  );

  const rows = useMemo(
    () => buildFlatRows(root, expandedMap, normalizedQuery, nodeStats),
    [root, expandedMap, normalizedQuery, nodeStats],
  );

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 15,
  });

  const measureElement = useCallback(
    (el: Element | null) => {
      if (el) virtualizer.measureElement(el);
    },
    [virtualizer],
  );

  const toggleRow = (row: FlatRow) => {
    setExpandedMap((prev) => ({ ...prev, [row.id]: !row.isExpanded }));
  };

  const startRename = (row: FlatRow) => {
    setEditingId(row.id);
    setEditingValue(row.displayNode.name);
  };

  const cancelRename = () => {
    setEditingId(null);
    setEditingValue("");
  };

  const commitRename = async (row: FlatRow) => {
    const newName = editingValue.trim();
    setEditingId(null);
    if (!newName || newName === row.displayNode.name) return;
    try {
      await renameTargetFolder(row.displayNode.path, newName);
      await replanPreview();
    } catch (err) {
      console.error("Failed to rename target folder:", err);
    }
  };

  const handleFileClick = (
    row: FlatRow,
    index: number,
    e: React.MouseEvent,
  ) => {
    const key = getSourceKey(row.displayNode);

    if (e.shiftKey && lastClickedIndex !== null) {
      const start = Math.min(lastClickedIndex, index);
      const end = Math.max(lastClickedIndex, index);
      setSelectedPaths((prev) => {
        const next = new Set(prev);
        for (let i = start; i <= end; i++) {
          const r = rows[i];
          if (r && !r.displayNode.isDir) next.add(getSourceKey(r.displayNode));
        }
        return next;
      });
    } else if (e.ctrlKey || e.metaKey) {
      setSelectedPaths((prev) => {
        const next = new Set(prev);
        if (next.has(key)) next.delete(key);
        else next.add(key);
        return next;
      });
      setLastClickedIndex(index);
    } else {
      setSelectedPaths(new Set([key]));
      setLastClickedIndex(index);
    }
  };

  // dragenter/dragleave bubble from child elements (icons, badges, text) as
  // the pointer moves within a row, so a naive set/clear on enter/leave
  // flickers. Count nested enter/leave pairs per row and only clear once
  // the count returns to zero, i.e. the pointer has actually left the row.
  const handleRowDragEnter = (row: FlatRow) => {
    const next = (dragEnterCounts.current.get(row.id) ?? 0) + 1;
    dragEnterCounts.current.set(row.id, next);
    setDragOverId(row.id);
  };

  const handleRowDragLeave = (row: FlatRow) => {
    const next = (dragEnterCounts.current.get(row.id) ?? 1) - 1;
    if (next <= 0) {
      dragEnterCounts.current.delete(row.id);
      setDragOverId((prev) => (prev === row.id ? null : prev));
    } else {
      dragEnterCounts.current.set(row.id, next);
    }
  };

  const handleDrop = async (row: FlatRow, e: React.DragEvent) => {
    e.preventDefault();
    dragEnterCounts.current.delete(row.id);
    setDragOverId(null);
    const raw = e.dataTransfer.getData("text/plain");
    if (!raw) return;

    let srcPaths: string[];
    try {
      const parsed = JSON.parse(raw);
      srcPaths = Array.isArray(parsed) ? parsed : [raw];
    } catch {
      srcPaths = [raw];
    }
    srcPaths = srcPaths.filter((p) => p && p !== row.displayNode.path);
    if (srcPaths.length === 0) return;

    try {
      for (const srcPath of srcPaths) {
        await setForcedTarget(srcPath, row.displayNode.path);
      }
      await replanPreview();
      setSelectedPaths(new Set());
    } catch (err) {
      console.error("Failed to set forced target:", err);
    }
  };

  // Highlight search matches
  const renderHighlighted = (name: string) => {
    if (!normalizedQuery) return name;
    const index = name.toLowerCase().indexOf(normalizedQuery);
    if (index === -1) return name;
    return (
      <>
        {name.slice(0, index)}
        <Text span c="yellow.5">
          {name.slice(index, index + normalizedQuery.length)}
        </Text>
        {name.slice(index + normalizedQuery.length)}
      </>
    );
  };

  // Subtly dim substrings detected as filename "noise" (chapter/volume numbers, etc.)
  const renderName = (name: string, noiseRanges?: [number, number][]) => {
    if (!noiseRanges || noiseRanges.length === 0)
      return renderHighlighted(name);

    const ranges = [...noiseRanges].sort((a, b) => a[0] - b[0]);
    const segments: { text: string; noise: boolean }[] = [];
    let cursor = 0;
    for (const [start, end] of ranges) {
      if (start < cursor || start >= end) continue;
      if (start > cursor)
        segments.push({ text: name.slice(cursor, start), noise: false });
      segments.push({ text: name.slice(start, end), noise: true });
      cursor = end;
    }
    if (cursor < name.length)
      segments.push({ text: name.slice(cursor), noise: false });

    return segments.map((seg, i) =>
      seg.noise ? (
        <Text key={i} span c="dimmed" style={{ opacity: 0.55 }}>
          {seg.text}
        </Text>
      ) : (
        <span key={i}>{renderHighlighted(seg.text)}</span>
      ),
    );
  };

  return (
    <div ref={parentRef} style={{ height: "100%", overflowY: "auto" }}>
      <div
        style={{
          height: virtualizer.getTotalSize(),
          width: "100%",
          position: "relative",
        }}
      >
        {virtualizer.getVirtualItems().map((virtualItem: VirtualItem) => {
          const row = rows[virtualItem.index];
          const {
            displayNode,
            depth,
            nameChain,
            plannedMoves,
            expandable,
            isExpanded,
          } = row;

          const isSourceFile =
            !displayNode.isDir && plannedMovesBySource.has(displayNode.path);
          const isExcluded = excludedPaths.has(displayNode.path);
          const forcedTarget = forcedTargets.get(displayNode.path);
          const isRenamable = displayNode.isDir && plannedMoves > 0;
          const isEditing = editingId === row.id;
          const isDragOver = dragOverId === row.id;
          const isSelected =
            !displayNode.isDir && selectedPaths.has(getSourceKey(displayNode));

          let bgColor: string | undefined;
          if (!displayNode.isDir && displayNode.operation) {
            bgColor = "rgba(144, 238, 144, 0.3)"; // light green
          } else if (displayNode.isDir && displayNode.isNew) {
            bgColor = "rgba(144, 238, 144, 0.3)";
          } else if (displayNode.isDir && depth > 0 && plannedMoves > 0) {
            bgColor = "rgba(173, 216, 230, 0.3)"; // light blue
          }
          if (isSelected) {
            bgColor = "rgba(34, 139, 230, 0.35)"; // selection: mantine blue
          }
          if (isDragOver) {
            bgColor = "rgba(34, 139, 230, 0.45)";
          }

          return (
            <div
              key={virtualItem.key}
              data-index={virtualItem.index}
              ref={measureElement}
              style={{
                position: "absolute",
                top: 0,
                left: 0,
                width: "100%",
                transform: `translateY(${virtualItem.start}px)`,
              }}
            >
              <Group
                gap={6}
                wrap="nowrap"
                className="item-actions"
                style={{
                  position: "relative",
                  paddingLeft: depth * 12,
                  minHeight: ROW_HEIGHT,
                  cursor: expandable ? "pointer" : "default",
                  userSelect: "none",
                  backgroundColor: isSourceFile
                    ? "rgba(255, 255, 0, 0.3)"
                    : bgColor,
                  borderRadius: 4,
                  outline: isDragOver
                    ? "2px dashed var(--mantine-color-blue-5)"
                    : undefined,
                  outlineOffset: isDragOver ? -2 : undefined,
                }}
                onClick={(e) => {
                  if (displayNode.isDir) {
                    if (expandable && !isEditing) toggleRow(row);
                    return;
                  }
                  handleFileClick(row, virtualItem.index, e);
                }}
                onDragOver={
                  displayNode.isDir
                    ? (e) => {
                        e.preventDefault();
                        e.dataTransfer.dropEffect = "move";
                      }
                    : undefined
                }
                onDragEnter={
                  displayNode.isDir
                    ? (e) => {
                        e.preventDefault();
                        handleRowDragEnter(row);
                      }
                    : undefined
                }
                onDragLeave={
                  displayNode.isDir ? () => handleRowDragLeave(row) : undefined
                }
                onDrop={
                  displayNode.isDir ? (e) => handleDrop(row, e) : undefined
                }
              >
                {/* Expand/Collapse Icon */}
                <Group
                  gap={0}
                  justify="center"
                  style={{ width: 16, flexShrink: 0 }}
                >
                  {displayNode.isDir &&
                    (expandable ? (
                      isExpanded ? (
                        <CaretDownIcon size={14} />
                      ) : (
                        <CaretRightIcon size={14} />
                      )
                    ) : (
                      <MinusIcon size={14} />
                    ))}
                </Group>

                {/* Node Name */}
                {isEditing ? (
                  <TextInput
                    size="xs"
                    autoFocus
                    value={editingValue}
                    onChange={(e) => setEditingValue(e.currentTarget.value)}
                    onClick={(e) => e.stopPropagation()}
                    onBlur={() => commitRename(row)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") commitRename(row);
                      if (e.key === "Escape") cancelRename();
                    }}
                    style={{ flex: 1, minWidth: 0 }}
                  />
                ) : (
                  <Text
                    size="sm"
                    fw={displayNode.isDir ? 600 : 400}
                    truncate
                    draggable={!displayNode.isDir}
                    onDragStart={
                      !displayNode.isDir
                        ? (e) => {
                            e.dataTransfer.effectAllowed = "move";
                            const key = getSourceKey(displayNode);
                            const payload =
                              selectedPaths.has(key) && selectedPaths.size > 1
                                ? Array.from(selectedPaths)
                                : [key];
                            e.dataTransfer.setData(
                              "text/plain",
                              JSON.stringify(payload),
                            );
                          }
                        : undefined
                    }
                    onDoubleClick={(e) => {
                      if (!isRenamable) return;
                      e.stopPropagation();
                      startRename(row);
                    }}
                  >
                    {displayNode.isDir
                      ? t("fileSorter.previewTree.folderEmoji") + " "
                      : t("fileSorter.previewTree.fileEmoji") + " "}
                    {displayNode.isDir
                      ? nameChain.map((n, i) => (
                          <span key={i}>
                            {renderHighlighted(n)}
                            {i < nameChain.length - 1 ? "/" : ""}
                          </span>
                        ))
                      : renderName(nameChain[0], displayNode.noiseRanges)}
                  </Text>
                )}

                {/* Manual Group Badge */}
                {displayNode.isDir && displayNode.isManualGroup && (
                  <Tooltip
                    label={t("fileSorter.manualGroups.manualGroupBadgeTooltip")}
                    withArrow
                    openDelay={300}
                  >
                    <Badge size="xs" color="grape" variant="light">
                      {t("fileSorter.manualGroups.manualGroupBadge")}
                    </Badge>
                  </Tooltip>
                )}

                {/* Planned Moves Badge */}
                {plannedMoves > 0 && displayNode.isDir && (
                  <Tooltip
                    label={t("fileSorter.previewTree.filesWillMove", {
                      count: plannedMoves,
                      plural: plannedMoves > 1 ? "s" : "",
                    })}
                    withArrow
                    openDelay={300}
                  >
                    <Badge size="xs" color="cyan" variant="light">
                      {plannedMoves}
                    </Badge>
                  </Tooltip>
                )}

                {/* File Actions */}
                {!displayNode.isDir && !displayNode.operation && (
                  <>
                    {isSourceFile && (
                      <Tooltip
                        label={t("fileSorter.previewTree.sourceFile", {
                          targets: plannedMovesBySource
                            .get(displayNode.path)!
                            .map((op) => op.destinationFolder)
                            .join(", "),
                        })}
                        withArrow
                        openDelay={300}
                      >
                        <Badge size="xs" color="yellow" variant="light">
                          Source
                        </Badge>
                      </Tooltip>
                    )}

                    <FileSorterItemActions
                      path={displayNode.path}
                      isExcluded={isExcluded}
                      forcedTarget={forcedTarget}
                      replanPreview={replanPreview}
                    />
                  </>
                )}
              </Group>
            </div>
          );
        })}
      </div>
    </div>
  );
};

export default SortPreviewTree;
