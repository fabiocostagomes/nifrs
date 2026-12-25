class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.6.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.6.0/nifrs-v0.6.0-aarch64-apple-darwin.tar.gz"
      sha256 "969111c1766b829055056658438e31129977052b4cda1b146790976fbbb93a73"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.6.0/nifrs-v0.6.0-x86_64-apple-darwin.tar.gz"
      sha256 "458976f2ad4a87b119493d6740c52e2ad84965f9c2302e668a86f38f55f97557"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.6.0/nifrs-v0.6.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "0c55aec7f074f722810647797c6cae3645153dd21c8d514845d6fc3559639b80"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.6.0/nifrs-v0.6.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "f335303543c74a4dd13b9ef9ce5f5799f04020e2bb5c0ec5597f4596d8f43101"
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
