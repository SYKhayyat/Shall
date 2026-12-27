use super::*;

/// The .NET SDK prints this banner ahead of the first table on a fresh account. Before the
/// parser anchored itself to the `Package ...` header, every sentence here split into two
/// words and became a package.
const FIRST_RUN_BANNER: &str = "\
Welcome to .NET 8.0!
---------------------
SDK Version: 8.0.101

Telemetry
---------
The .NET tools collect usage data in order to help us improve your experience. It is collected by Microsoft and shared with the community. You can opt-out of telemetry by setting the DOTNET_CLI_TELEMETRY_OPTOUT environment variable to '1' or 'true' using your favorite shell.

Read more about .NET CLI Tools telemetry: https://aka.ms/dotnet-cli-telemetry

----------------
Installed an ASP.NET Core HTTPS development certificate.
To trust the certificate run 'dotnet dev-certs https --trust' (Windows and macOS only).
Learn about HTTPS: https://aka.ms/dotnet-https
----------------
Find out what's new: https://aka.ms/dotnet-whats-new
Explore documentation: https://learn.microsoft.com/dotnet/core/tools/
Report issues and find source on GitHub: https://github.com/dotnet/cli
Use 'dotnet --help' to see available commands or visit: https://aka.ms/dotnet-cli-docs
--------------------------------------------------------------------------------------
";

#[test]
fn the_first_run_banner_is_not_a_listing() {
    let table = format!(
        "{FIRST_RUN_BANNER}\n\
         Package Id      Version      Commands\n\
         --------------------------------------\n\
         dotnetsay       2.1.4        dotnetsay\n"
    );
    let res = parse_dotnet_list(&table).expect("the table under the banner parses");
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].name, "dotnetsay");
    assert_eq!(res[0].version.as_deref(), Some("2.1.4"));

    // The search listing carries the same banner and the same table furniture.
    let search = format!(
        "{FIRST_RUN_BANNER}\n\
         Package ID      Latest Version      Authors      Downloads\n\
         --------------  ------------------  -----------  ---------\n\
         dotnet-ef       8.0.0               Microsoft    123456\n"
    );
    let res = parse_dotnet_search(&search).expect("the search table under the banner parses");
    assert_eq!(res.len(), 1);
    assert_eq!(res[0].name, "dotnet-ef");
    assert_eq!(res[0].version.as_deref(), Some("8.0.0"));
}
