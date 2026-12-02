import type { Plugin } from "../lib/api";
import type { PluginManage } from "../state/pluginManage";
import { Button } from "./Button";

/** Props for {@link UninstallConfirm}. */
export interface UninstallConfirmProps {
  /** The plugin whose uninstall awaits an answer. */
  plugin: Plugin;
  /** Confirming and cancelling the uninstall. */
  manage: PluginManage;
  /** Receives the confirm button, so the owner can move the focus to the question. */
  confirmRef: (el: HTMLButtonElement) => void;
}

/**
 * The question under "Uninstall" in the detail panel: what is removed and what
 * stays, with the confirming button (named after the plugin, so it cannot be
 * mistaken for the one that asked) and Cancel.
 */
export function UninstallConfirm(props: UninstallConfirmProps) {
  return (
    <div class="st-confirm" role="group" aria-label={`Uninstall ${props.plugin.name}`}>
      <p class="st-note">
        Uninstall {props.plugin.name}? Its file is removed and its proposals go. Your items and the data it stored stay, and
        installing it again picks them up.
      </p>
      <div class="st-detail-actions">
        <Button
          ref={props.confirmRef}
          size="sm"
          variant="danger"
          disabled={props.manage.uninstalling()}
          onClick={() => void props.manage.confirmUninstall()}
        >
          Uninstall {props.plugin.name}
        </Button>
        <Button size="sm" variant="ghost" onClick={props.manage.cancelUninstall}>
          Cancel
        </Button>
      </div>
    </div>
  );
}
