import { useActiveServiceRoute, usePlatformInvoke, useServiceRoutes } from "./ServiceRoutes";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Search, X, Check, RefreshCw, ChevronRight, Image, Video, MessageSquare } from "lucide-react";
import { BRAND_ICON_URLS } from "../provider-brand-icons";
import { brandIconIsColor, brandIconKey } from "../provider-brands";
import type { AccountGroup } from "./groupCache";
import { useModelDirectory } from "./ModelDirectoryContext";
import { catalogModelKinds, catalogModels } from "./modelDirectory";
import { AppSelect } from "../AppSelect";
import "./media-select.css";
import { mediaRouteUrls, withSelectedImageGuide } from "./mediaRoutes";
import {
  filterGroupModelEntries,
  initialGroup,
  keyGroup,
  selectableGroupModels,
  sortModelsForDisplay,
  type GroupModelEntry,
  type ModelChoice,
  type ModelGroupKey,
  type ModelKind,
} from "./modelGroups";

import "./recharge.css";
import "./responsive.css";
import "./model-dialog.css";

const legacyGroup = "";

const priceYuan = (price: number | null, currency = "USD") => price !== null && Number.isFinite(price)
  ? `${currency === "CNY" ? "¥" : "$"}${price.toLocaleString("zh-CN", {minimumFractionDigits: 2, maximumFractionDigits: 6})}` : "—";

const formatRate = (rate?: number | null) =>
  typeof rate === "number" && Number.isFinite(rate) ? `${Number(rate.toFixed(3))}×` : null;

export function ModelDialog({keyId, models, value, groupId, busy, onApply, onClose, kind = "text"}: {
  kind?: ModelKind; keyId: number; models: string[]; value: string; groupId?: string | null; busy: boolean;
  onApply: (choice: ModelChoice) => Promise<void>; onClose: () => void;
}) {
  const invoke = usePlatformInvoke();
  const {routes, setLocked} = useServiceRoutes();
  const platform = routes.platform;
  const {route} = useActiveServiceRoute();
  const guide = mediaRouteUrls(route.origin).guide;
  const dialog = useRef<HTMLDialogElement>(null);
  const searchInput = useRef<HTMLInputElement>(null);
  const [query, setQuery] = useState("");
  const [searchScope, setSearchScope] = useState<"all" | "group">("all");
  const [choice, setChoice] = useState<{group: string; model: string} | null>(null);
  const [saving, setSaving] = useState(false), [error, setError] = useState("");
  const {directory: account, loading, refresh, rememberKey} = useModelDirectory();
  const [browsedGroup, setBrowsedGroup] = useState<string | null>(null);
  const groupError = account?.warning;

  const currentKey = account?.keys.find(key => key.id === keyId);
  const defaultGroup = groupId ?? (currentKey ? keyGroup(currentKey, platform) : null);
  const groups = account?.groups ?? [];
  const kinds = catalogModelKinds(account?.catalogs);
  const currentGroup = groups.find(group => group.id === defaultGroup);
  const modelsForGroup = (id: string) => {
    const pricing = account?.catalogs.get(id);
    return selectableGroupModels(platform, kind, catalogModels(pricing), !pricing && id === currentGroup?.id ? models : [], kinds);
  };
  const visibleGroups = groups.filter(group => modelsForGroup(group.id).length > 0);
  const priority = (group: AccountGroup) =>
    group.id === defaultGroup ? 0 : group.name.toLowerCase() === "default" ? 1 : group.recommended ? 2 : 3;
  const orderedGroups = [...visibleGroups].sort((left, right) => priority(left) - priority(right));
  const legacyModels = selectableGroupModels(platform, kind, models, [], kinds);
  const showLegacy = !currentGroup && legacyModels.length > 0 && (keyId > 0 || kind !== "text");
  const defaultGroupId = currentGroup?.id ?? (showLegacy ? legacyGroup : null);
  const activeGroup = visibleGroups.some(group => group.id === browsedGroup) || (showLegacy && browsedGroup === legacyGroup)
    ? browsedGroup
    : initialGroup(visibleGroups, defaultGroup)?.id ?? (showLegacy ? legacyGroup : null);

  useEffect(() => {
    const opener = document.activeElement as HTMLElement;
    const modal = dialog.current;
    modal?.showModal();
    return () => {modal?.close(); opener?.focus();};
  }, []);

  const trimmedQuery = query.trim();
  const searching = trimmedQuery.length > 0;
  const showAllSearch = searching && searchScope === "all";

  const groupMeta = useMemo(() => {
    const map = new Map<string, {name: string; description?: string | null; rate?: number | null; models: string[]}>();
    if (showLegacy) {
      map.set(legacyGroup, {
        name: "现有连接",
        models: sortModelsForDisplay(legacyModels, kind, defaultGroupId === legacyGroup ? value : undefined),
      });
    }
    for (const group of orderedGroups) {
      const list = sortModelsForDisplay(
        modelsForGroup(group.id),
        kind,
        group.id === defaultGroupId ? value : undefined,
      );
      map.set(group.id, {
        name: group.name,
        description: group.description,
        rate: group.rate_multiplier,
        models: list,
      });
    }
    return map;
  }, [orderedGroups, showLegacy, legacyModels, kind, defaultGroupId, value, account]);

  const allEntries = useMemo<GroupModelEntry[]>(() => {
    const items: GroupModelEntry[] = [];
    for (const [gid, meta] of groupMeta.entries()) {
      const pricing = gid ? account?.catalogs.get(gid) : undefined;
      for (const model of meta.models) {
        const price = pricing?.models.find(row => row.model === model);
        items.push({
          groupId: gid,
          groupName: meta.name,
          rateMultiplier: meta.rate,
          model,
          description: price?.description,
        });
      }
    }
    return items;
  }, [groupMeta, account]);

  const allSearchMatches = useMemo(
    () => (searching ? filterGroupModelEntries(allEntries, trimmedQuery) : []),
    [searching, allEntries, trimmedQuery],
  );

  const matchCountByGroup = useMemo(() => {
    const counts = new Map<string, number>();
    for (const item of allSearchMatches) {
      counts.set(item.groupId, (counts.get(item.groupId) ?? 0) + 1);
    }
    return counts;
  }, [allSearchMatches]);

  const activeMeta = activeGroup !== null ? groupMeta.get(activeGroup) : undefined;
  const activePricing = activeGroup ? account?.catalogs.get(activeGroup) : undefined;
  const currentGroupEntries = useMemo<GroupModelEntry[]>(() => {
    if (activeGroup === null || !activeMeta) return [];
    const entries = activeMeta.models.map(model => {
      const price = activePricing?.models.find(row => row.model === model);
      return {
        groupId: activeGroup,
        groupName: activeMeta.name,
        rateMultiplier: activeMeta.rate,
        model,
        description: price?.description,
      };
    });
    return searching ? filterGroupModelEntries(entries, trimmedQuery) : entries;
  }, [activeGroup, activeMeta, activePricing, searching, trimmedQuery]);

  const displayedEntries = showAllSearch ? allSearchMatches : currentGroupEntries;

  const effectiveSelection: {group: string; model: string} | null = choice
    ? (groupMeta.get(choice.group)?.models.includes(choice.model) ? choice : null)
    : (activeGroup !== null && activeGroup === defaultGroupId && value && activeMeta?.models.includes(value)
      ? {group: activeGroup, model: value}
      : null);

  const selectedGroupMeta = effectiveSelection ? groupMeta.get(effectiveSelection.group) : undefined;
  const selectedPricing = effectiveSelection?.group ? account?.catalogs.get(effectiveSelection.group) : activePricing;
  const label = {text: "文字", image: "图片", video: "视频"}[kind];
  const KindIcon = {text: MessageSquare, image: Image, video: Video}[kind];

  const applySelection = async (target = effectiveSelection) => {
    if (!target || saving || busy) return;
    const valid = groupMeta.get(target.group)?.models.includes(target.model);
    if (!valid) return;
    setSaving(true);
    setLocked(true);
    setError("");
    try {
      const targetGroupId = target.group || defaultGroup;
      const result = await invoke<{key?: ModelGroupKey}>("fastaiapi_account", {
        action: "apply_model_binding",
        body: {kind, model: target.model, group_id: targetGroupId, key_id: keyId, route: routes.selected},
      });
      if (result.key) rememberKey(result.key);
      await onApply({model: target.model, groupId: targetGroupId, keyId: result.key?.id ?? keyId});
      onClose();
    } catch (error) {
      setError(String(error));
    } finally {
      setSaving(false);
      setLocked(false);
    }
  };

  const browse = (group: string) => {
    setBrowsedGroup(group);
    if (searching) {
      // 搜索时点左侧分组直接切到该分组结果，不清空搜索词，方便对比同模型在不同分组的价格。
      setSearchScope("group");
    }
    setError("");
  };

  const clearSearch = () => {
    setQuery("");
    setSearchScope("all");
    searchInput.current?.focus();
  };

  const working = saving;
  const groupButton = (id: string, name: string, description?: string | null, rate?: number | null) => {
    const totalCount = groupMeta.get(id)?.models.length ?? 0;
    const hitCount = searching ? (matchCountByGroup.get(id) ?? 0) : totalCount;
    const rateLabel = formatRate(rate);
    const isDefaultRow = defaultGroupId === id;
    const isPressed = !showAllSearch && activeGroup === id;
    const dimmed = searching && hitCount === 0;
    return <button type="button" key={id} className={`fast-model-group${dimmed ? " is-dimmed" : ""}`}
      aria-pressed={isPressed} disabled={busy || working}
      onClick={() => browse(id)} title={description || name}>
      <span>
        <strong>{name}</strong>
        <span className="fast-model-group-meta">
          {isDefaultRow && <small className="fast-model-group-default">当前默认</small>}
          {rateLabel && <small className="fast-model-group-rate">{rateLabel}</small>}
          <small className="fast-model-group-count">{searching ? `命中 ${hitCount}` : `${totalCount} 个`}</small>
        </span>
      </span>
      <ChevronRight size={15} aria-hidden="true"/>
    </button>;
  };

  const activeDesc = !showAllSearch && activeMeta?.description && activeMeta.description.trim() !== activeMeta.name.trim()
    ? activeMeta.description.trim()
    : "";

  return createPortal(
    <dialog ref={dialog} className="fast-payment-dialog fast-key-dialog fast-model-dialog" aria-labelledby="fast-model-title"
      onCancel={event => {event.preventDefault(); if (!working) onClose();}}
      onClick={event => {if (event.target === event.currentTarget && !working) onClose();}}>
      <div className="fast-dialog-content">
        <header className="fast-dialog-head">
          <div><h2 id="fast-model-title">选择默认{label}模型</h2>
            <p className="fast-model-current">当前默认 · {currentGroup?.name || (value ? "现有连接" : "未设置")}<strong>{value || "未设置"}</strong></p>
          </div>
          <button type="button" className="fast-dialog-close" aria-label="关闭模型选择" disabled={busy || working} onClick={onClose}><X size={20}/></button>
        </header>
        <div className="fast-model-columns">
          <aside className="fast-model-groups" aria-label="模型分组">
            <h3>模型分组 · {orderedGroups.length + (showLegacy ? 1 : 0)}</h3>
            <div className="fast-model-compact-group">
              <span>模型分组</span>
              <AppSelect ariaLabel="模型分组" className="fast-styled-select" value={activeGroup ?? ""}
                disabled={busy || working || !visibleGroups.length} onChange={browse} placeholder="暂无可用分组"
                options={[
                  ...(showLegacy ? [{value: legacyGroup, label: "现有连接"}] : []),
                  ...orderedGroups.map(group => ({value: group.id, label: group.name,
                    hint: [group.id === defaultGroup ? "当前默认" : "", formatRate(group.rate_multiplier) ?? ""].filter(Boolean).join(" · ") || undefined})),
                ]}/>
            </div>
            <div className="fast-model-group-scroll">
              {showLegacy && groupButton(legacyGroup, "现有连接")}
              {orderedGroups.map(group => groupButton(group.id, group.name, group.description, group.rate_multiplier))}
              {!visibleGroups.length && !showLegacy && !groupError && <p>{account ? `暂无提供${label}模型的分组` : "正在加载分组…"}</p>}
            </div>
            {groupError && <p className="fast-model-hint" role="status">{groupError}</p>}
          </aside>
          <section className="fast-model-results" aria-label={`${label}模型`}>
            <div className="fast-group-caption">
              <span>
                {showAllSearch
                  ? `全部分组搜索 · 命中 ${allSearchMatches.length} 个`
                  : `${activeMeta?.name || label + "模型"} · ${activeMeta?.models.length ?? 0} 个${kind === "text" && activePricing ? ` · ${activePricing.currency === "CNY" ? "人民币" : "美元"} / 百万 tokens` : ""}`}
              </span>
              <button type="button" disabled={busy || working || loading} onClick={() => void refresh()}><RefreshCw size={13}/>刷新列表</button>
            </div>
            {activeDesc && <p className="fast-group-description">{activeDesc}</p>}
            <label className="fast-group-search">
              <Search size={16}/>
              <input spellCheck={false} autoCapitalize="off" autoCorrect="off" ref={searchInput} aria-label="搜索模型"
                placeholder="跨分组搜索模型或分组名（如 claude、opus、gpt-6、特价）…"
                value={query}
                onChange={event => {
                  const next = event.target.value;
                  setQuery(next);
                  if (next.trim()) setSearchScope("all");
                }}
                onKeyDown={event => {
                  if (event.key === "Enter" && effectiveSelection) {
                    event.preventDefault();
                    void applySelection();
                  } else if (event.key === "Escape" && query) {
                    event.stopPropagation();
                    clearSearch();
                  }
                }}/>
              {query && <button type="button" className="fast-search-clear" aria-label="清空搜索" onClick={clearSearch}><X size={14}/></button>}
            </label>
            {searching && <div className="fast-search-scope" role="tablist" aria-label="搜索范围">
              <button type="button" role="tab" aria-selected={searchScope === "all"} onClick={() => setSearchScope("all")}>
                全部分组 ({allSearchMatches.length})
              </button>
              {activeMeta && <button type="button" role="tab" aria-selected={searchScope === "group"} onClick={() => setSearchScope("group")}>
                仅 {activeMeta.name} ({matchCountByGroup.get(activeGroup ?? "") ?? 0})
              </button>}
            </div>}
            {!showAllSearch && activePricing?.pricing_warning && <p className="fast-model-hint fast-model-warning" role="status">{activePricing.pricing_warning}</p>}
            <div className="fast-group-list" role="radiogroup" aria-label="可用模型">
              {displayedEntries.map(entry => {
                const entryPricing = entry.groupId ? account?.catalogs.get(entry.groupId) : undefined;
                const price = entryPricing?.models.find(row => row.model === entry.model);
                const brand = brandIconKey(price?.icon ?? "", price?.vendor_icon ?? "") ?? brandIconKey(entry.model);
                const icon = brand ? BRAND_ICON_URLS[brand] : undefined;
                const unit = price?.billing_unit === "second" ? "每秒" : price?.billing_unit === "image" ? "每张" : "每次调用";
                const note = entry.model.endsWith("-sol") ? "推理强" : entry.model.endsWith("-luna") ? "性价比高" : "";
                const isDefaultCard = entry.groupId === defaultGroupId && entry.model === value;
                const isSelected = effectiveSelection?.group === entry.groupId && effectiveSelection?.model === entry.model;
                const rateLabel = formatRate(entry.rateMultiplier);
                return <label key={`${entry.groupId}::${entry.model}`} className={isSelected ? "selected" : ""}
                  onDoubleClick={() => {
                    const target = {group: entry.groupId, model: entry.model};
                    setChoice(target);
                    setBrowsedGroup(entry.groupId);
                    void applySelection(target);
                  }}>
                  <input type="radio" name="default-model" checked={isSelected} disabled={busy || working}
                    onChange={() => {
                      setChoice({group: entry.groupId, model: entry.model});
                      setBrowsedGroup(entry.groupId);
                    }}/>
                  <span className="fast-model-card-content">
                    <span className="fast-model-card-name">
                      {icon && brand ? <img className={brandIconIsColor(brand) ? "" : "is-monochrome"} src={icon} alt=""/> : <KindIcon aria-hidden="true"/>}
                      <span className="fast-model-card-title">{entry.model}</span>
                      {showAllSearch && <span className="fast-model-group-badge">{entry.groupName}{rateLabel ? ` · ${rateLabel}` : ""}</span>}
                    </span>
                    {price?.description && <span className="fast-model-card-description">{withSelectedImageGuide(price.description, guide)}</span>}
                    {(note || isDefaultCard) && <span className="fast-model-card-tags">
                      {note && <em>{note}</em>}{isDefaultCard && <em className="is-current">当前默认</em>}
                    </span>}
                    {price?.unit_price != null ? <span className="fast-model-unit-price"><b>{priceYuan(price.unit_price, entryPricing?.currency)}</b><small>{unit}</small></span>
                      : price?.unit_tiers?.length ? <span className="fast-model-unit-tiers">{price.unit_tiers.map((tier, index) =>
                        <span className="fast-model-unit-price" key={index}><b>{priceYuan(tier.price, entryPricing?.currency)}</b><small>{[tier.label, unit].filter(Boolean).join(" · ")}</small></span>
                      )}</span>
                      : price?.tiers.length ? <span className="fast-model-price-table">
                        <span className="fast-model-price-row is-heading"><span>上下文</span><span>输入</span><span>输出</span><span>缓存读取</span></span>
                        {price.tiers.map((tier, index) => <span className="fast-model-price-row" key={index}><span>{tier.label}</span><b>{priceYuan(tier.input, entryPricing?.currency)}</b><b>{priceYuan(tier.output, entryPricing?.currency)}</b><b>{priceYuan(tier.cache, entryPricing?.currency)}</b></span>)}
                        {price.time_pricing && <small>标准时段价格，其他时段按平台分时倍率计费</small>}
                      </span> : <small className="fast-model-price-unavailable">{price?.pricing_note || (loading ? "正在获取价格…" : "价格暂不可用")}</small>}
                  </span>
                  {isSelected && <Check className="fast-model-selected-check" size={17} aria-hidden="true"/>}
                </label>;
              })}
              {!displayedEntries.length && <p role="status">
                {loading ? "正在加载模型…" : searching ? "没有匹配的模型，试试换个关键词或点「清空搜索」" : `此分组暂无可选${label}模型`}
              </p>}
            </div>
          </section>
        </div>
        <footer className="fast-model-footer">
          {error && <div className="fast-payment-error" role="alert">{error}</div>}
          <div className="fast-model-footer-bar">
            <p className="fast-model-hint">
              {effectiveSelection && selectedGroupMeta
                ? <>已选：<strong>{selectedGroupMeta.name}</strong> / <strong>{effectiveSelection.model}</strong> · 双击卡片可直接确认</>
                : <>{selectedPricing?.rate_multiplier != null && <>显示价格已计入适用倍率。 </>}{kind === "text" ? "切换后重启 Codex 生效。" : "默认分组与模型用于后续媒体任务。"}</>}
            </p>
            <button type="button" className="fast-pay-primary" disabled={busy || working || loading || !effectiveSelection}
              onClick={() => void applySelection()}>{saving ? "正在验证并绑定…" : "设为默认分组和模型"}</button>
          </div>
        </footer>
      </div>
    </dialog>, document.body
  );
}
