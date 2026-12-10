import { describe, expect, it } from "vitest";
import { classesOf, methodLine, ownPackages, resourceClass, shortType } from "./springModel";

describe("springModel", () => {
  it("reads classes from bean resources", () => {
    expect(resourceClass("file [/Users/x/shop/target/classes/com/demo/shop/web/CheckoutController.class]")).toBe("com.demo.shop.web.CheckoutController");
    expect(resourceClass("class path resource [com/demo/shop/Config.class]")).toBe("com.demo.shop.Config");
    expect(resourceClass("file [/p/build/classes/kotlin/main/com/demo/A.class]")).toBe("com.demo.A");
    expect(resourceClass("URL [jar:file:/m2/x.jar!/org/X.class]")).toBeUndefined();
    expect(resourceClass(null)).toBeUndefined();
  });

  it("names a bean's classes without proxies", () => {
    expect(classesOf("com.demo.Foo$$SpringCGLIB$$0", null)).toEqual(["com.demo.Foo"]);
    expect(classesOf("org.springframework.web.client.RestTemplate", "class path resource [com/demo/Config.class]")).toEqual(["org.springframework.web.client.RestTemplate", "com.demo.Config"]);
    expect(classesOf("jdk.proxy2.$Proxy91", "file [/a/target/classes/com/demo/Repo.class]")).toEqual(["com.demo.Repo"]);
    expect(shortType("com.demo.Foo$$SpringCGLIB$$0")).toBe("Foo");
  });

  it("finds the project's packages", () => {
    expect(ownPackages([
      { resource: "file [/a/target/classes/com/demo/shop/web/C.class]" },
      { resource: "file [/a/target/classes/com/demo/shop/S.class]" },
      { resource: "class path resource [org/springframework/boot/X.class]" },
    ], "/a")).toEqual(["com.demo.shop"]);
  });

  it("finds method declarations, not calls", () => {
    const src = "class C {\n  void a() { return checkout(x); }\n  @PostMapping\n  public ResponseEntity<Order> checkout(@RequestBody Cart c) {\n    this.checkout(c);\n  }\n  fun list(): List<String> = listOf()\n}";
    expect(methodLine(src, "checkout")).toBe(4);
    expect(methodLine("  fun list(): List<String>", "list")).toBe(1);
    expect(methodLine("x.list()", "list")).toBeUndefined();
  });
});
