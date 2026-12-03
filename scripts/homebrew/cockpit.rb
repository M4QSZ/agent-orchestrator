cask "cockpit" do
  version :latest
  sha256 :no_check

  url "https://github.com/M4QSZ/agent-orchestrator/releases/latest/download/Cockpit-macos-arm64.dmg"
  name "Cockpit"
  desc "Native desktop workspace for AI coding agents"
  homepage "https://github.com/M4QSZ/agent-orchestrator"

  depends_on arch: :arm64

  app "Cockpit.app"
end
