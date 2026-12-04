use actix_web::{HttpRequest, HttpResponse, delete, web::Data};
use askama::Template;
use base64::{Engine, engine::general_purpose};
use futures::TryStreamExt;
use mongodb::bson::{self};
use redis::aio;
use tracing::instrument;

use crate::{
    endpoints::templates::ImagesTemplate,
    images::Image,
    models::{mongo, redis_conf},
    settings,
};

// const MAX_SIZE: usize = 16_777_216; // 16 MB

#[allow(clippy::future_not_send)]
#[instrument(
    name = "User Deletes a submitted blog",
    level = "info",
    target = "User Images",
    skip(req, mongo_client, redis_client)
)]
#[delete("/delete_image")]
pub async fn delete_image(
    mongo_client: Data<mongodb::Client>,
    redis_client: Data<aio::ConnectionManager>,
    req: HttpRequest,
) -> HttpResponse {
    tracing::info!("Deleting an uploaded image");

    // tracing::warn!("match info: {:#?}", req.match_info());

    let data = req.full_url();

    // tracing::warn!("Data: {:#?}", data.query().expect("no query"));
    // let image: Image =
    //     serde_json::from_str(data.query().expect("No query")).expect("fail to deserialize");

    let source = data
        .query()
        .expect("no query")
        .split('=')
        .next_back()
        .expect("no last value");

    let user_oid = match redis_conf::authenticated_user_id(&req, &mongo_client, &redis_client).await
    {
        Ok(user_oid) => user_oid,
        Err(err) => {
            tracing::error!(?err, "Unable to authenticate the user");
            return HttpResponse::Unauthorized().finish();
        }
    };

    tracing::warn!("The oid of the User trying to delete: {user_oid:#?}");

    let db = match mongo::establish_connection(&mongo_client.as_ref().clone()).await {
        Ok(db) => db,
        Err(err) => {
            tracing::error!("Unable to procure the database: {err:#?}");
            return HttpResponse::InternalServerError().json(format!("{err}"));
        }
    }
    .collection::<Image>(&match settings::get() {
        Ok(settings) => settings.mongo.collection,
        Err(err) => {
            tracing::error!("Unable to procure database settings: {err:#?}");
            return HttpResponse::InternalServerError().json(format!("{err}"));
        }
    });

    // let filter = bson::doc! {
    //     "source": source
    // };

    let filter = bson::doc! {
        "source": { "$exists": true },
        "$expr": {
            "$eq": [
                { "$substrCP": ["$source", 0, 255]},
                source
            ]
        }
    };

    match db.delete_one(filter).await {
        Ok(result) => {
            tracing::info!("Deleted the image: {result:#?}");
        }
        Err(err) => {
            tracing::error!("Failed to delete the image: {err}");
            return HttpResponse::InternalServerError().json(format!("{err}"));
        }
    }

    // Get all of the images for this user
    let db = mongo::establish_connection(&mongo_client)
        .await
        .expect("mongo error")
        .collection::<Image>("Images");

    let filter = bson::doc! {
        "user_id": user_oid
    };

    let mut cursor = match db.find(filter).await {
        Ok(data) => data,
        Err(err) => {
            tracing::error!("Unable to query all of the images: {err}");
            return HttpResponse::InternalServerError().json("{err:#?}");
        }
    };

    let mut images: Vec<String> = vec![];

    while let Ok(Some(image)) = cursor.try_next().await {
        tracing::warn!("Loaded an image");
        let encoded: String = general_purpose::STANDARD.encode(&image.source.bytes);
        images.push(encoded);
    }

    let template = ImagesTemplate { images };

    let render = template.render().expect("failed to render");

    HttpResponse::Ok().body(render)
}
