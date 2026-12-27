class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.12.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.0/nifrs-v0.12.0-aarch64-apple-darwin.tar.gz"
      sha256 "8f4f4ab9afe20d709c3cab03ed6ec497bf516f7097522709214105a5753a5244"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.0/nifrs-v0.12.0-x86_64-apple-darwin.tar.gz"
      sha256 "d19207f86d9bda197c10608bff374f0a6c41edb8d9b09806a20ba66efd807492"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.0/nifrs-v0.12.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "3a80d8ab2e0fc2ae20b48bfb6eff24161c1535888daa745af9820cd2dc4204d1"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.12.0/nifrs-v0.12.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "f5bf385ea5d6cd1e6d26085d38b0bd4405108782b6cb57e75dd448318bfe4163"
    end
  end

  def install
    bin.install "nifrs"
    doc.install "README.md", "DM-SANS-OFL.txt"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/nifrs --version")
  end
end
