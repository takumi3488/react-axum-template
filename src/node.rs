use std::{path::Path, time::Duration};

use anyhow::Result;
use indicatif::{ProgressBar, ProgressStyle};
use tokio::{
    fs::{create_dir_all, read_to_string, remove_dir_all, remove_file, rename, write},
    process::Command,
};

use crate::bar;

const FARM_CONFIG_TEXT: &str = include_str!("../template/farm.config.ts");
const INDEX_TSX_TEXT: &str = include_str!("../template/index.tsx");
const MAIN_TSX_TEXT: &str = include_str!("../template/main.tsx");
const INDEX_HTML_TEXT: &str = include_str!("../template/index.html");
const E2E_TEST_TEXT: &str = include_str!("../template/e2e.test.ts");
const BUNFIG_TEXT: &str = include_str!("../template/bunfig.toml");

struct NpmPackage {
    name: String,
    dev: bool,
}

impl NpmPackage {
    pub fn new(name: &str, dev: bool) -> Self {
        Self {
            name: name.to_string(),
            dev,
        }
    }

    pub fn to_install_command_args(&self) -> Vec<&str> {
        let mut args = vec![self.name.as_str()];
        if self.dev {
            args.push("-d");
        }
        args
    }
}

pub struct Node {
    pub project_name: String,
}

impl Node {
    pub fn new(project_name: &str) -> Self {
        Self {
            project_name: project_name.to_string(),
        }
    }

    async fn setup_project_structure(&self) -> Result<()> {
        let project_path = Path::new(&self.project_name);

        // create farm project
        let bar = bar!("Creating farm project...", 1);
        Command::new("bun")
            .args([
                "create",
                "farm@latest",
                &self.project_name,
                "--template",
                "react",
            ])
            .output()
            .await?;
        bar.finish();

        // rename src/ to page/
        rename(
            format!("{}/src", &self.project_name),
            format!("{}/page", &self.project_name),
        )
        .await?;
        let tsconfig_buf = project_path.join("tsconfig.json");
        let tsconfig_text = read_to_string(&tsconfig_buf)
            .await?
            .replace(r#""include": ["src"],"#, r#""include": ["page", "tests"],"#)
            .replace(
                r#""strict": true,"#,
                "\"strict\": true,\n    \"types\": [\"node\"],",
            );
        write(&tsconfig_buf, tsconfig_text).await?;
        write(project_path.join("farm.config.ts"), FARM_CONFIG_TEXT).await?;

        // remove default files
        remove_dir_all(project_path.join("public")).await?;
        remove_dir_all(project_path.join("page/assets")).await?;
        remove_file(project_path.join("index.html")).await?;
        remove_file(project_path.join("page/index.css")).await?;
        remove_file(project_path.join("page/main.css")).await?;
        remove_file(project_path.join("page/typings.d.ts")).await?;

        // point the scaffold's README at bun
        let readme_buf = project_path.join("README.md");
        let readme_text = read_to_string(&readme_buf)
            .await?
            .replace("pnpm install", "bun install")
            .replace("pnpm ", "bun run ");
        write(&readme_buf, readme_text).await?;

        // set default files
        write(project_path.join("page/index.tsx"), INDEX_TSX_TEXT).await?;
        write(project_path.join("page/main.tsx"), MAIN_TSX_TEXT).await?;
        write(project_path.join("page/index.html"), INDEX_HTML_TEXT).await?;
        create_dir_all(project_path.join("tests")).await?;
        write(project_path.join("tests/e2e.test.ts"), E2E_TEST_TEXT).await?;

        Ok(())
    }

    async fn install_dependencies(&self) -> Result<()> {
        // install dependencies
        let bar = bar!("Installing dependencies...", 2);
        Command::new("bun")
            .arg("install")
            .current_dir(&self.project_name)
            .output()
            .await?;
        bar.finish();

        // upgrade dependencies
        let bar = bar!("Upgrading dependencies...", 3);
        Command::new("bun")
            .args(["update", "--latest"])
            .current_dir(&self.project_name)
            .output()
            .await?;
        bar.finish();

        // add dependencies
        let bar = bar!("Adding dependencies...", 4);
        let dependencies = vec![
            NpmPackage::new("@playwright/test", true),
            NpmPackage::new("@types/node", true),
        ];
        for dependency in dependencies {
            let mut args = vec!["add"];
            args.extend(dependency.to_install_command_args());
            Command::new("bun")
                .args(&args)
                .current_dir(&self.project_name)
                .output()
                .await?;
        }
        bar.finish();

        Ok(())
    }

    async fn configure_checks(&self) -> Result<()> {
        let project_path = Path::new(&self.project_name);

        // set formatter and linter config
        let bar = bar!("Configuring bun fmt and bun lint...", 5);
        write(project_path.join("bunfig.toml"), BUNFIG_TEXT).await?;
        bar.finish();

        // add check and playwright scripts
        let package_json_buf = project_path.join("package.json");
        let package_json_text = read_to_string(&package_json_buf).await?.replace(
            r#""scripts": {"#,
            r#""scripts": {
    "check": "bun fmt --no-script --check ./page && bun lint --no-script ./page && bun check --no-script",
    "check:write": "bun fmt --no-script ./page && bun lint --no-script --fix ./page",
    "e2e": "playwright test","#,
        );
        write(&package_json_buf, package_json_text).await?;

        // run check:write
        let bar = bar!("Linting project...", 6);
        let response = Command::new("bun")
            .args(["run", "check:write"])
            .current_dir(&self.project_name)
            .output()
            .await?;
        if !response.status.success() {
            anyhow::bail!(
                "Failed to lint project: {}",
                String::from_utf8_lossy(&response.stderr)
            );
        }
        bar.finish();

        Ok(())
    }

    async fn verify_setup(&self) -> Result<()> {
        // install playwright
        let bar = bar!("Installing playwright...", 7);
        Command::new("bun")
            .arg("run")
            .arg("playwright:install")
            .arg("--with-deps")
            .current_dir(&self.project_name)
            .output()
            .await?;
        bar.finish();

        // check if the project is created successfully
        let bar = bar!("Checking project...", 8);
        let response = Command::new("bun")
            .args(["run", "check"])
            .current_dir(&self.project_name)
            .output()
            .await?;
        if !response.status.success() {
            anyhow::bail!("Failed to check project");
        }
        bar.finish();

        Ok(())
    }

    pub async fn create_project(&self) -> Result<()> {
        self.setup_project_structure().await?;
        self.install_dependencies().await?;
        self.configure_checks().await?;
        self.verify_setup().await?;
        Ok(())
    }
}
