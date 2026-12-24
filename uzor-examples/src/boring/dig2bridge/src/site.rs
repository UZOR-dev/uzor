//! An opt-in network guest. The caller grants exact HTTPS hosts out of band.
use super::*;
use tokio::time::sleep;

pub fn sites() -> Vec<String> {
    std::env::var("UZOR_BORING_MEDIA_SITES").unwrap_or_default().split(',')
        .map(|s|s.trim().to_ascii_lowercase())
        .filter(|s|s.len()<=253&&s.contains('.')&&s.split('.').all(|part|
            !part.is_empty()&&part.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-')))
        .filter(|s|s.rsplit('.').next().is_some_and(|s|s.bytes().all(|c|c.is_ascii_alphabetic())))
        .take(32).collect()
}
pub fn permitted(url:&str,sites:&[String])->bool {
    let Some(rest)=url.strip_prefix("https://") else{return false};
    let host=rest.split(['/', '?', '#']).next().unwrap_or_default();
    !url.contains(['\\','\n','\r'])&&sites.iter().any(|s|host.eq_ignore_ascii_case(s))
}

pub async fn open(page:&CdpSession,url:&str,allowed:Vec<String>)->Result<()> {
    if !permitted(url,&allowed){return Err("hostname outside the supplied site list".into())}
    page.call("Page.enable",None).await?;
    page.call("Network.setBypassServiceWorker",Some(json!({"bypass":true}))).await?;
    page.call("Network.setBlockedURLs",Some(json!({"urls":["file://*","http://*","ws://*","wss://*","ftp://*"]}))).await?;
    page.client().root_session().call("Browser.setDownloadBehavior",Some(json!({"behavior":"deny"}))).await?;
    let hosts=serde_json::to_string(&allowed)?;
    let mut rx=page.client().subscribe();
    let target=page.clone();
    tokio::spawn(async move{
        while let Ok(event)=rx.recv().await {
            if event.session_id.as_deref()!=target.session_id(){continue}
            if event.method=="Page.javascriptDialogOpening"{
                let _=target.call("Page.handleJavaScriptDialog",Some(json!({"accept":false}))).await;
            }
            if event.method!="Fetch.requestPaused"{continue}
            let Some(p)=event.params else{continue};
            let req=&p["request"];
            let allow=matches!(req["method"].as_str(),Some("GET"|"HEAD"))&&
                req["url"].as_str().is_some_and(|s|permitted(s,&allowed));
            let (method,args)=if allow{
                ("Fetch.continueRequest",json!({"requestId":p["requestId"]}))
            }else{
                let why=if p["resourceType"]=="Document"{"Aborted"}else{"BlockedByClient"};
                ("Fetch.failRequest",json!({"requestId":p["requestId"],"errorReason":why}))
            };
            let _=target.call(method,Some(args)).await;
        }
    });
    page.call("Fetch.enable",Some(json!({"patterns":[{"urlPattern":"*","requestStage":"Request"}]}))).await?;
    // Keep a blocked link from replacing the current page with a network error.
    // This is a UX guard. The independent Fetch check also covers redirects.
    let guard=r#"document.addEventListener('click',e=>{
        window.uzorDenied=false
        const a=e.target.closest?.('a[href]')
        if(!a)return
        const u=new URL(a.href,location.href)
        if(u.protocol!=='https:'||u.port||u.username||u.password||!HOSTS.includes(u.hostname)){
            e.preventDefault()
            window.uzorDenied=true
        }else if(a.target==='_blank')a.target='_self'
    },true)"#.replace("HOSTS",&hosts);
    page.call("Page.addScriptToEvaluateOnNewDocument",Some(json!({"worldName":"uzor-map","source":guard}))).await?;
    let receipt=page.call("Page.navigate",Some(json!({"url":url}))).await?;
    if let Some(reason)=receipt["errorText"].as_str(){return Err(format!("navigation failed {reason}").into())}
    Ok(())
}

pub async fn navigate(page:&CdpSession,direction:i64)->Result<()> {
    if direction==0{
        page.call("Page.reload",None).await?;
    }else{
        let history=page.call("Page.getNavigationHistory",None).await?;
        let pos=history["currentIndex"].as_i64().unwrap_or_default()+direction.signum();
        if pos<0{return Ok(())}
        let entry=&history["entries"][pos as usize];
        if entry["url"].as_str().is_some_and(|v|permitted(v,&sites())){
            page.call("Page.navigateToHistoryEntry",Some(json!({"entryId":entry["id"]}))).await?;
        }
    }
    Ok(())
}

async fn inspect(page:&CdpSession)->Result<Value>{
    let tree=page.call("Page.getFrameTree",None).await?;
    let frame=&tree["frameTree"]["frame"];
    if !frame["url"].as_str().is_some_and(|s|permitted(s,&sites())){return Err("unavailable page".into())}
    let world=page.call("Page.createIsolatedWorld",Some(json!({"frameId":frame["id"],"worldName":"uzor-map"}))).await?;
    let reply=page.call("Runtime.evaluate",Some(json!({"contextId":world["executionContextId"],
        "expression":include_str!("site.js"),"returnByValue":true,"awaitPromise":true}))).await?;
    if !reply["result"]["value"].is_object(){return Err("navigation in progress".into())}
    Ok(reply["result"]["value"].clone())
}

pub async fn observe(page:&CdpSession,after_navigation:bool)->Result<Value>{
    if after_navigation{sleep(Duration::from_millis(220)).await;}
    let mut last=None;
    for _ in 0..45{
        if let Ok(row)=inspect(page).await{
            let done=row["state"]["ready"]==true;
            last=Some(row);
            if done{break}
        }
        sleep(Duration::from_millis(70)).await;
    }
    let mut row=last.ok_or("no page")?;
    let h=page.call("Page.getNavigationHistory",None).await?;
    let i=h["currentIndex"].as_u64().unwrap_or(0) as usize;
    let allowed=sites();
    let valid=|j|h["entries"][j as usize]["url"].as_str().is_some_and(|url|permitted(url,&allowed));
    row["state"]["back"]=json!(i>0&&valid(i-1));
    row["state"]["forward"]=json!(valid(i+1));
    row["state"]["index"]=json!(i);
    Ok(row)
}
