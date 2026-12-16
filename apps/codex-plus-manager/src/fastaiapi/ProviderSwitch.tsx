import { AppSelect } from "../AppSelect";
import { CxCard, CxRow, CxSection } from "../cx-layout";
import { CODEX_GATEWAY_RELAY_ID, normalizeSettings, relayProtocolLabel } from "../app-shared";
import { syncLegacyRelayFields } from "../relay-profile-editing";
import type { Actions, BackendSettings } from "../app-types";
import { t, tf } from "@/i18n";

/**
 * 账号概览里的「切换供应商」：在 TuMeiAPI、FastAiAPI 与官方登录配置之间切换。
 * 上游 2.9 去掉了 Agent 概览页（原来这个下拉在那里），FastAiApi 发行版又隐藏了「连接与供应商」页，
 * 所以在这里保留同一入口；切换沿用 App 的 switchRelayProfile 事务（保存、回滚与备份）。
 */
export function ProviderSwitch({ form, actions }: { form: BackendSettings; actions: Actions }) {
  const normalized = normalizeSettings(form);
  const activeProfile = normalized.relayProfiles.find((profile) => profile.id === normalized.activeRelayId);
  const gatewayManaged = activeProfile?.id === CODEX_GATEWAY_RELAY_ID;
  const status = gatewayManaged
    ? t("经 Codex++ 网关")
    : activeProfile
      ? tf("直连 · {0}", [[activeProfile.name || t("未命名供应商"), relayProtocolLabel(activeProfile.protocol), activeProfile.model].filter(Boolean).join(" · ")])
      : t("还没有配置供应商。");
  const switchTo = (profileId: string) => {
    if (!profileId || profileId === normalized.activeRelayId) return;
    void actions.switchRelayProfile(syncLegacyRelayFields({ ...normalized, activeRelayId: profileId }), normalized.activeRelayId);
  };
  if (!activeProfile || normalized.relayProfiles.length < 2) return null;
  return (
    <CxSection className="fast-provider-switch" title={t("Codex 连接")}>
      <CxCard>
        <CxRow detail={status} title={t("当前供应商")}>
          <AppSelect
            ariaLabel={t("切换供应商")}
            disabled={actions.relaySwitching || !normalized.relayProfilesEnabled}
            onChange={(next) => switchTo(next)}
            options={normalized.relayProfiles.map((profile) => ({ value: profile.id, label: profile.name || t("未命名供应商") }))}
            size="sm"
            title={!normalized.relayProfilesEnabled ? t("供应商配置切换已关闭，在供应商配置页打开后才能切换") : t("切换供应商")}
            value={normalized.activeRelayId}
          />
        </CxRow>
      </CxCard>
    </CxSection>
  );
}
