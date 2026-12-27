class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.16.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.1/nifrs-v0.16.1-aarch64-apple-darwin.tar.gz"
      sha256 "14a20891569a856d1b01dce9918019ade6fc0b32460b35b8c400b3de754ad7d4"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.1/nifrs-v0.16.1-x86_64-apple-darwin.tar.gz"
      sha256 "38470f7676b18578181020783275bf3d7042fb0da742dd2ad60e50a0d1ca267a"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.1/nifrs-v0.16.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "a0e9484bc8cbbc1533c680ce5cb15243c9dcfb08d73cccba7eb1893fa7ca6f9c"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.16.1/nifrs-v0.16.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "5285af40bdea88a610dd012c9dab8e61f6751d6089b0d69e07446c1ced2062c1"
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
