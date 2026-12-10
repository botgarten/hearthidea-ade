# Third-Party Notices

Hearth IDE 2.0 includes material from the following projects.

## OpenIDEA — Apache License 2.0
https://github.com/l0ng-ai/openidea

- `src/styles/tokens.css` (Islands Light/Dark design tokens, editor colour schemes)
- `src/styles/base.css` (global base styles)
- `src/ui/icons/openidea/**` (icons)
- Layout metrics and interaction patterns of the workbench, tool windows, Run and Services views

## JetBrains IntelliJ Platform "expui" icons — Apache License 2.0
https://github.com/JetBrains/intellij-community

- `src/ui/icons/expui/**`

Monochrome icons were rewritten to use `currentColor`. Licensed under the Apache License,
Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Files are distributed on an
"AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND.

## Fonts — SIL Open Font License 1.1
- Inter (via @fontsource-variable/inter)
- JetBrains Mono (via @fontsource-variable/jetbrains-mono)

## Downloaded on demand (not bundled)
These are fetched by HearthIDEA into `~/Library/Application Support/Hearth/language-servers`
when you use the matching feature; they keep their own licenses.

- Eclipse JDT Language Server (jdtls) — Eclipse Public License 2.0, https://github.com/eclipse-jdtls/eclipse.jdt.ls
- Java Debug Server for Visual Studio Code (`com.microsoft.java.debug.plugin`, pinned version and checksum) —
  Eclipse Public License 1.0, https://github.com/microsoft/java-debug
- Spring Tools (`VMware.vscode-spring-boot` from Open VSX, pinned version and SHA-256; only the Spring Boot
  language server and its jdtls bundles are unpacked) — Eclipse Public License 1.0,
  https://github.com/spring-projects/spring-tools
