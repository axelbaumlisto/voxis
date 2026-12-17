class Voxis < Formula
  desc "Private voice dictation engine (Tauri + Rust)"
  homepage "https://voxis.top"
  url "https://github.com/axelbaumlisto/voxis/releases/download/v0.3.3/voxis-macos-arm64.tar.gz"
  version "0.3.3"
  sha256 "3d8737682fc86919e1008d5ead6b91cce63690d5cb2d906f613e31ed4038d88b"
  depends_on arch: :arm64

  def install
    bin.install "voxis-macos-arm64" => "voxis"
  end

  test do
    # `voxis --version` prints `voxis <version>` and exits before the GUI starts
    # (src-tauri/src/main.rs); the version comes from this formula's own DSL
    # value, which scripts/ci/update-homebrew.sh rewrites on every release.
    assert_match version.to_s, shell_output("#{bin}/voxis --version")
  end
end
