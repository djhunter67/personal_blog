use std::str::FromStr;

use actix_web::{
    HttpRequest, HttpResponse, delete,
    web::{self, Data},
};
use askama::Template;
use base64::{Engine, engine::general_purpose};
use futures::TryStreamExt;
use mongodb::bson::{self, oid};
use redis::aio;
use tracing::instrument;

use crate::{
    endpoints::templates::ImagesTemplate,
    images::Image,
    models::{mongo, redis_conf},
};

// const MAX_SIZE: usize = 16_777_216; // 16 MB

#[allow(clippy::future_not_send)]
#[instrument(
    name = "User Deletes a submitted blog",
    level = "info",
    target = "User Images",
    skip(req, mongo_client, redis_client)
)]
#[delete("/delete_image/{image_id}")]
pub async fn delete_image(
    mongo_client: Data<mongodb::Client>,
    redis_client: Data<aio::ConnectionManager>,
    req: HttpRequest,
    image_id: web::Path<String>,
) -> HttpResponse {
    tracing::info!("Deleting an uploaded image");

    tracing::warn!("match info: {:#?}", image_id);

    let user_oid = match redis_conf::authenticated_user_id(&req, &mongo_client, &redis_client).await
    {
        Ok(user_oid) => user_oid,
        Err(err) => {
            tracing::error!(?err, "Unable to authenticate the user");
            return HttpResponse::Unauthorized().finish();
        }
    };

    let image_id = match oid::ObjectId::from_str(&image_id) {
        Ok(val) => val,
        Err(err) => {
            tracing::warn!("Invalid image identification: {err}");
            return HttpResponse::NotAcceptable().json(format!("{err}"));
        }
    };

    tracing::warn!("The oid of the User trying to delete: {user_oid:#?}");

    // Get all of the images for this user
    let db = mongo::establish_connection(&mongo_client)
        .await
        .expect("mongo error")
        .collection::<Image>("Images");

    tracing::warn!("user oid: {}", user_oid);

    let filter = bson::doc! {
        "source": {"$exists": true },
        "_id":  image_id ,
    };

    // Delete the image
    match db.find_one_and_delete(filter).await {
        Ok(result) => {
            tracing::warn!("DB result: {}", result.is_some());
        }
        Err(err) => {
            tracing::error!("Failed to delete the image: {err:#?}");
            return HttpResponse::InternalServerError().json(format!("{err}"));
        }
    }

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

    let mut image_binary: Vec<String> = vec![];
    let mut image_id: Vec<oid::ObjectId> = vec![];

    while let Ok(Some(image)) = cursor.try_next().await {
        tracing::info!("Loaded an image");
        let encoded: String = general_purpose::STANDARD.encode(&image.source.bytes);
        image_binary.push(encoded);
        image_id.push(image.id.unwrap_or_default());
    }

    let template = ImagesTemplate {
        image_binary,
        image_id,
    };

    let render = template.render().expect("failed to render");

    HttpResponse::Ok().body(render)
}
