class Nifrs < Formula
  desc "Consulta instantânea e offline de dados abertos oficiais de Portugal por NIF"
  homepage "https://fabiocostagomes.github.io/nifrs/"
  version "0.7.0"
  license any_of: ["MIT", "Apache-2.0"]

  on_macos do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.7.0/nifrs-v0.7.0-aarch64-apple-darwin.tar.gz"
      sha256 "dba17fe2b8ade4796128578283a986e742ebd7e6d800a6aed55d654e0af9563e"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.7.0/nifrs-v0.7.0-x86_64-apple-darwin.tar.gz"
      sha256 "a6bf019824f8256d51ef85cb8d14054609629a462d456d8c9a81b320cf11819c"
    end
  end

  on_linux do
    on_arm do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.7.0/nifrs-v0.7.0-aarch64-unknown-linux-gnu.tar.gz"
      sha256 "ef6f7432997ba47a5b88d60cf8e9cc2f56cbaa1760c92562a8f9e9d42bf91a68"
    end
    on_intel do
      url "https://github.com/fabiocostagomes/nifrs/releases/download/v0.7.0/nifrs-v0.7.0-x86_64-unknown-linux-gnu.tar.gz"
      sha256 "4b69cb47cefb682332b22098c8fb6aaeba6990257b5fe38ec414eb5acb4612a3"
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
