class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.8.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.8.0/nifrs-v0.8.0-aarch64-apple-darwin.tar.gz"
      sha256 "cc4fa7f73c0bd1e0ec7627fd313e960bb55efb15570718f971771a63be88d3d5"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.8.0/nifrs-v0.8.0-x86_64-apple-darwin.tar.gz"
      sha256 "14a81e304f8a418d41fee831e0a59a1b9985a65d215387a3ec37e523778157de"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.8.0/nifrs-v0.8.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "1529ccbbf94d8a765e3899e09bfa3e227e70dfd2d76c8783e1ebe31a82f13e3a"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.8.0/nifrs-v0.8.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "3a0b07ae169f3ffb34ce83140aaefda30d5af9d751fe1d62182efc22747fbcda"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
