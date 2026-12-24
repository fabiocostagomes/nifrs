class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.4.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.1/nifrs-v0.4.1-aarch64-apple-darwin.tar.gz"
      sha256 "ab40745c4ad8258448590a800bd916735c9a5eebfd7ddd3c6e26ef673de2f8cb"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.1/nifrs-v0.4.1-x86_64-apple-darwin.tar.gz"
      sha256 "33d131bdbf3bc266c5b32a185e5a96b34004373ae05dd38dc3a748bb57e9807b"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.1/nifrs-v0.4.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "fe0bec2a6c78b830ee6117f24b64cfc00f5685e1d11b1711a910eb5983efadd3"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.4.1/nifrs-v0.4.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "f8f439344bcf299b0740c30f5e95825b917b9c2d245ce28a3a35d2d70e9dbbb7"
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
