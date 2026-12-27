class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.15.1"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.1/nifrs-v0.15.1-aarch64-apple-darwin.tar.gz"
      sha256 "664cf09398e1304daad18b5a9f45ab5324996efdbfc5099b370700924340b5c7"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.1/nifrs-v0.15.1-x86_64-apple-darwin.tar.gz"
      sha256 "d76d6d3f7933b7a9c205d74482ab827e5efb2c6255e8eceae5dc06280cc4c68f"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.1/nifrs-v0.15.1-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "0db9ec7bf1e63b02511816d2564f6350d283c56be9a9b67905d31fb6a16ddc94"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.15.1/nifrs-v0.15.1-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "3c06496422fa3c68d991500b6d0063c7276ddb659a8bc2b231d6f64ed89c2d2e"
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
